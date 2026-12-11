// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use aiagents::{
    aiagentloop::AIAgentLoop,
    cli::commandline::{help, parse_args},
    config::Config,
    generated_languages::Languages,
    generated_tasks::Tasks,
    generated_workspaces::Workspaces,
    runtimetools::buildsystem::Buildsystem,
    runtimetools::llmcall::LlmCall,
    workflows::select_workflow::WorkflowSelector,
};
use fsscanner::{pathfilter::Pathfilter, pathutils::normalize_path};
use std::fs;
use std::io::{BufRead, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

struct ManagedChild(Child);
impl Drop for ManagedChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn health_address(endpoint: &str) -> Result<&str, String> {
    let authority = endpoint
        .strip_prefix("http://")
        .and_then(|rest| rest.split('/').next())
        .filter(|value| !value.is_empty())
        .ok_or("Managed server requires a plain HTTP endpoint")?;
    Ok(authority)
}

fn health_ready(authority: &str) -> bool {
    let address = if authority.contains(':') {
        authority.to_owned()
    } else {
        format!("{authority}:80")
    };
    let Ok(addresses) = address.to_socket_addrs() else {
        return false;
    };
    for addr in addresses {
        let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(1)) else {
            continue;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
        if write!(
            stream,
            "GET /health HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\r\n"
        )
        .is_err()
        {
            continue;
        }
        let mut response = String::new();
        if std::io::BufReader::new(stream)
            .read_line(&mut response)
            .is_ok()
            && response.split_whitespace().nth(1) == Some("200")
        {
            return true;
        }
    }
    false
}

fn run_service(config: &Config, name: &str, task: bool) -> Result<u8, String> {
    let provider = config
        .get_provider(name)
        .ok_or_else(|| format!("Unknown provider '{name}'"))?;
    let interrupted = Arc::new(AtomicBool::new(false));
    #[cfg(feature = "signal-handling")]
    {
        let flag = Arc::clone(&interrupted);
        ctrlc::set_handler(move || flag.store(true, Ordering::SeqCst))
            .map_err(|err| err.to_string())?;
    }
    let authority = if task {
        Some(health_address(&provider.endpoint)?)
    } else {
        None
    };
    if let Some(authority) = authority
        && health_ready(authority)
    {
        return Err(format!("Inference endpoint already ready: {authority}"));
    }
    let mut server = ManagedChild(
        Command::new(&provider.llmbin)
            .arg("-m")
            .arg(provider.llmmodeldir.join(&provider.model))
            .args(&provider.llmparam)
            .spawn()
            .map_err(|err| err.to_string())?,
    );
    let status_code = |status: std::process::ExitStatus| {
        status
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .unwrap_or(1)
    };
    if !task {
        loop {
            if interrupted.load(Ordering::SeqCst) {
                return Ok(130);
            }
            if let Some(status) = server.0.try_wait().map_err(|err| err.to_string())? {
                return Ok(status_code(status));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    let deadline = Instant::now() + Duration::from_secs(300);
    loop {
        if interrupted.load(Ordering::SeqCst) {
            return Ok(130);
        }
        if let Some(status) = server.0.try_wait().map_err(|err| err.to_string())? {
            return Err(format!(
                "Inference server exited before readiness: {status}"
            ));
        }
        if health_ready(authority.expect("task endpoint")) {
            break;
        }
        if Instant::now() >= deadline {
            return Err("Inference server readiness timed out".into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    // Run the normal CLI in a child so even its explicit process::exit paths
    // cannot bypass the owning process's server cleanup.
    let mut args = std::env::args_os().skip(1);
    let mut forwarded = Vec::new();
    while let Some(arg) = args.next() {
        if arg == "-a" || arg == "--args" {
            forwarded.push(arg);
            forwarded.extend(args);
            break;
        }
        if arg == "-r" || arg == "--run" || arg == "-p" || arg == "--provider" {
            let _ = args.next();
        } else {
            forwarded.push(arg);
        }
    }
    let mut workflow = ManagedChild(
        Command::new(std::env::current_exe().map_err(|err| err.to_string())?)
            .args(["-p", name])
            .args(forwarded)
            .spawn()
            .map_err(|err| err.to_string())?,
    );
    loop {
        if interrupted.load(Ordering::SeqCst) {
            return Ok(130);
        }
        if let Some(status) = workflow.0.try_wait().map_err(|err| err.to_string())? {
            return Ok(status_code(status));
        }
        if let Some(status) = server.0.try_wait().map_err(|err| err.to_string())? {
            return Err(format!("Inference server exited during workflow: {status}"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(err) => {
            eprintln!("Error: {err}");
            help();
            return;
        }
    };

    if args.help {
        help();
        return;
    }

    let is_workspace = args.is_workspace();
    let config = match Config::load_or_create(args.config.clone()) {
        Ok(config) => config,
        Err(err) => {
            eprintln!(
                "cannot load {:?}, check path, may be version conflict. Move or save/delete in this case: {:?}",
                args.config, err
            );
            std::process::exit(1);
        }
    };

    if let Some(name) = &args.start_service {
        let code = match run_service(&config, name, !args.task.is_empty()) {
            Ok(code) => code,
            Err(err) => {
                eprintln!("FAIL: {err}");
                1
            }
        };
        std::process::exit(i32::from(code));
    }

    let filter_paths: Vec<PathBuf> = if args.pathfilter.is_empty() {
        config
            .writefilter
            .iter()
            .chain(config.readfilter.iter())
            .map(PathBuf::from)
            .collect()
    } else {
        args.pathfilter.clone()
    };
    if filter_paths.is_empty() {
        eprintln!(
            "No path filter configured; specify -f/--pathfilter or config.writefilter/config.readfilter"
        );
        std::process::exit(1);
    }
    let filter = Pathfilter::new(filter_paths);

    let src_path = std::env::current_dir().unwrap_or_else(|err| {
        eprintln!("failed to determine current directory: {err}");
        std::process::exit(1);
    });
    let ws_path = args.workspace.clone().unwrap_or_else(|| src_path.clone());
    let bs = {
        let detected = if is_workspace {
            Buildsystem::from_dir(&ws_path)
        } else {
            Buildsystem::from_dir(&src_path)
        };
        if detected.is_none() {
            Buildsystem::from_versioned_project(&src_path)
        } else {
            detected
        }
    };

    let task_name = args.task.clone();
    let task_opt = Tasks::parse(&task_name);
    let task = task_opt.unwrap_or(Tasks::FixCode);

    // Language-independent workflows do not need a build system or language prompt.
    let lang_str = if WorkflowSelector::requires_language(task) {
        let lang_name = args.language.clone().unwrap_or_else(|| {
            bs.inferred_language()
                .unwrap_or_else(|| {
                    eprintln!(
                        "Cannot infer language from build system '{}'; specify -l/--lang",
                        bs.as_str()
                    );
                    std::process::exit(1);
                })
                .as_str()
                .to_string()
        });
        match Languages::parse(&lang_name) {
            Some(lang) => lang.get_prompt().into(),
            None => fs::read_to_string(&lang_name).unwrap_or_else(|err| {
                eprintln!(
                    "Unknown language and failed to load file '{}': {}",
                    lang_name, err
                );
                std::process::exit(1);
            }),
        }
    } else {
        String::new()
    };

    let task_str = match &args.taskdata {
        Some(taskdata) => taskdata.data.clone(),
        None => match task_opt {
            Some(task) => match task.get_prompt().into() {
                Some(prompt) => prompt.to_string(),
                None => fs::read_to_string(&task_name).unwrap_or_else(|err| {
                    eprintln!(
                        "Unknown task and failed to load file '{}': {}",
                        task_name, err
                    );
                    std::process::exit(1);
                }),
            },
            None => {
                eprintln!("No --task set");
                std::process::exit(1);
            }
        },
    };

    let ws_str: String = match args.workspace {
        Some(_) => Workspaces::Sandboxspace.get_prompt().into(),
        None => Workspaces::Srcspace.get_prompt().into(),
    };

    let combined_task = format!("{}\n{}\n{}", lang_str, task_str, ws_str);

    let target_path: PathBuf = {
        match args.builddir {
            Some(bd) => bd,
            None => normalize_path(&bs.get_default_builddir()),
        }
    };

    let provider = match args.provider.as_deref() {
        Some(name) => config.get_provider(name).unwrap_or_else(|| {
            eprintln!("Unknown provider '{name}'");
            std::process::exit(1);
        }),
        None => match config.get_selected_provider() {
            Some(provider) => provider,
            None => return,
        },
    };

    let mut subtask_vec = Vec::<String>::with_capacity(args.subtask.len());
    for subtask in args.subtask {
        let data = fs::read_to_string(&subtask).unwrap_or_else(|err| {
            eprintln!("failed to load subtask file '{:?}': {}", subtask, err);
            std::process::exit(1);
        });
        subtask_vec.push(data);
    }

    // Inline messages use the same persistent subtask context as extra -t files.
    subtask_vec.extend(args.message);

    let llm_call = LlmCall::new(
        &config,
        provider,
        src_path.clone(),
        args.workspace.clone(),
        task,
        combined_task,
        subtask_vec,
        &filter,
        &args.select,
        args.debug,
        args.tokens,
    );

    let src_path2 = src_path.clone();
    let ws = WorkflowSelector::new(
        &config,
        &llm_call,
        bs,
        &src_path2,
        &ws_path,
        &target_path,
        &args.task_args,
    );
    let workflow = ws.select(task);

    let ailoop = AIAgentLoop::new(
        config.clone(),
        src_path,
        args.workspace,
        &filter,
        workflow,
        args.debug,
    );

    if !ailoop.run() {
        std::process::exit(1);
    }
}
