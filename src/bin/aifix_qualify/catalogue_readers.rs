// SPDX-License-Identifier: Apache-2.0

use super::{
    field_history::master_folder,
    fixtures::{Result, copy_tree, document, output_directory, read, run, sha, write},
    metrics::{load_master, text, values},
};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn member(root: &Path, name: &Value) -> Result<PathBuf> {
    let path = root.join(text(name)?).canonicalize()?;
    if !path.starts_with(root.canonicalize()?) {
        return Err("Snapshot member is outside its copied collection".into());
    }
    Ok(path)
}

fn moved_collection(root: &Path, dest: &Path, ir: &Value, id: &str, borrowed: &str) -> Result<()> {
    copy_tree(root, dest)?;
    let manifest = read(&dest.join("manifest.json"))?;
    write(&member(dest, &manifest["semantic_ir"])?, ir)?;
    for path in manifest["messages"]
        .as_object()
        .ok_or("Missing components")?
        .values()
    {
        let path = member(dest, path)?;
        let mut component = read(&path)?;
        let graph = &mut component["graph"];
        if !values(&graph["nodes"]).any(|n| n["id"] == id) {
            continue;
        }
        let has_edges = values(&graph["edges"]).any(|e| e["from"] == id);
        let nodes = values(&ir["graph"]["nodes"])
            .filter(|n| {
                (has_edges && n["id"] == borrowed)
                    || values(&graph["nodes"]).any(|old| old["id"] == n["id"])
            })
            .collect::<Vec<_>>();
        let edges = values(&ir["graph"]["edges"])
            .filter(|e| {
                (has_edges && e["from"] == id) || values(&graph["edges"]).any(|old| old == *e)
            })
            .collect::<Vec<_>>();
        *graph = json!({"nodes":nodes,"edges":edges});
        write(&path, &component)?;
    }
    Ok(())
}

fn row(ir: &Value, id: &str, reviewed: bool) -> Result<(String, String)> {
    let node = values(&ir["graph"]["nodes"])
        .find(|n| n["id"] == id)
        .ok_or("Missing declaration")?;
    let alternative = values(&node["alternatives"])
        .find(|a| !reviewed || a["origin"] == "reviewed_original_catalogue")
        .ok_or("Missing original alternative")?;
    Ok((
        text(&alternative["name"])?.into(),
        text(&alternative["declaration_evidence"])?.into(),
    ))
}

fn publish(reader: &str, doc: &Path, ir: &Path, out: &Path, label: &str) -> Result<i32> {
    run(
        Command::new(reader)
            .arg("--batch-json")
            .arg(doc)
            .arg(ir)
            .arg(out.join(label)),
        &out.join(format!("{label}.log")),
    )
}

fn generate(reader: &str, master: &Path, out: &Path, label: &str) -> Result<i32> {
    run(
        Command::new(reader)
            .arg("--generate-from-json")
            .arg(master.join("manifest.json"))
            .arg("--output")
            .arg(out.join(label)),
        &out.join(format!("{label}.log")),
    )
}

pub(super) fn execute(args: &[String]) -> Result<()> {
    let [folder, ir, base, candidate, at, other, out] = args else {
        return Err("Usage: catalogue-readers DOCUMENT IR BASE_READER CANDIDATE_READER REVIEWED_OFFSET OTHER_OFFSET OUTPUT".into());
    };
    let folder = Path::new(folder);
    let source = document(folder)?;
    let root = master_folder(folder)?;
    let master = load_master(&root)?;
    let out = output_directory(Path::new(out))?;
    let ir = Path::new(ir);
    let mut moved = read(ir)?;
    if moved != master.ir || fs::read_to_string(&source)? != master.source {
        return Err("Raw IR and master inputs differ".into());
    }
    let at = at.parse::<usize>()?;
    let other = other.parse::<usize>()?;
    let id = format!("declaration:{at}");
    let (name, original) = row(&moved, &id, true)?;
    let (same, borrowed) = row(&moved, &format!("declaration:{other}"), false)?;
    if same != name || original == borrowed {
        return Err("Expected separate rows with exactly the same spelling".into());
    }
    let graph = &mut moved["graph"];
    let node = graph["nodes"]
        .as_array_mut()
        .and_then(|nodes| nodes.iter_mut().find(|n| n["id"] == id))
        .ok_or("Missing graph declaration")?;
    for alt in node["alternatives"]
        .as_array_mut()
        .ok_or("Missing alternatives")?
    {
        if alt["origin"] == "reviewed_original_catalogue" && alt["declaration_evidence"] == original
        {
            alt["declaration_evidence"] = json!(borrowed);
        }
    }
    let keep_original =
        values(&node["alternatives"]).any(|a| a["declaration_evidence"] == original);
    let edges = graph["edges"].as_array_mut().ok_or("Missing graph edges")?;
    let position = edges
        .iter()
        .position(|edge| {
            edge["from"] == id && edge["role"] == "declaration" && edge["to"] == original
        })
        .ok_or("Missing original row link")?;
    let mut link = edges[position].clone();
    link["to"] = json!(borrowed);
    if keep_original {
        edges.push(link);
    } else {
        edges[position] = link;
    }
    let changed = out.join("moved.json");
    write(&changed, &moved)?;
    if publish(candidate, &source, ir, &out, "original")? != 0
        || generate(candidate, &root, &out, "original-generated")? != 0
    {
        return Err("Candidate rejected original positive".into());
    }
    let base_ir = publish(base, &source, &changed, &out, "baseline-raw")?;
    moved_collection(&root, &out.join("moved-master"), &moved, &id, &borrowed)?;
    let base_master = generate(base, &out.join("moved-master"), &out, "baseline-generated")?;
    let a = publish(candidate, &source, &changed, &out, "moved-raw")?;
    let b = generate(
        candidate,
        &out.join("moved-master"),
        &out,
        "moved-generated",
    )?;
    for label in ["moved-raw", "moved-generated"] {
        if !fs::read_to_string(out.join(format!("{label}.log")))?.contains("original row") {
            return Err("Reader rejected the moved input at a different boundary".into());
        }
    }
    let mut stale = master.source.clone();
    if stale.get(at..at + name.len()) != Some(name.as_str()) {
        return Err("Stale name location".into());
    }
    stale.replace_range(at..at + name.len(), &"_".repeat(name.len()));
    let stale_source = out.join(source.file_name().ok_or("Missing source name")?);
    fs::write(&stale_source, &stale)?;
    let stale_master = out.join("stale-master");
    copy_tree(&root, &stale_master)?;
    let manifest = read(&stale_master.join("manifest.json"))?;
    write(&member(&stale_master, &manifest["source"])?, &json!(stale))?;
    let c = publish(candidate, &stale_source, ir, &out, "stale-raw")?;
    let d = generate(candidate, &stale_master, &out, "stale-generated")?;
    if [a, b, c, d].contains(&0) {
        return Err("Candidate reader accepted moved or stale evidence".into());
    }
    write(
        &out.join("results.json"),
        &json!({"source_sha256":sha(&source)?,"ir_sha256":sha(ir)?,"baseline_sha256":sha(Path::new(base))?,"candidate_sha256":sha(Path::new(candidate))?,"name":name,"at":at,"original_row":original,"borrowed_row":borrowed,"original_candidate_exits":[0,0],"moved_baseline_exits":[base_ir,base_master],"moved_candidate_exits":[a,b],"stale_candidate_exits":[c,d]}),
    )
}
