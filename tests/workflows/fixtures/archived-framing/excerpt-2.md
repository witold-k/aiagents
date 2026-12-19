## 2.2 Syntax

The OpenAMIP format specified here is in Backus-Naur form (BNF). The format specification below accommodates both legacy commands and key-values introduced in the OpenAMIP Standard version 1.17 release.

Key value names are lower camel case (initial letter lower case, subsequent words first letter capitalized).

```txt
<msg>::=<msg_body><optional_whitespace>'
  |<msg_body><optional_whitespace>'#'<comment_body>'
<comment_body>::=<non_newline>|<non_newline><comment_body>
<non_newline>::={any printable character except '\n'}
<msg_body>::=<o_message>|<normal_message>
<o_message>::='0' '{line1, 69 times any char}' '{line 2, 69 times any char}<satname>
<satname>::''|' '{satname, at most 24 times any char}
<normal_message>::=<msg_type><param_list><kv_list>
<msg_type>::=<string>
<param_list>::=''|<whitespace><param><param_list>
<param>::=<binary>|<float>|<int>|<string>
 Inventory>::='1'|'0'
<int>::='-'<natural>|<natural>
<float::=<int>'.'<natural>|<int>
<natural>::=<digit>|<digit><natural>
-digit>::='0'||1'||2'||3'||4'||5'||6'||7'||8'||9'
<string>::=<string_char>|<string_char><string>
<string_char>::={any printable character except '=', '#', ' ' and '\n'}
(kv_list>::=''|<whitespace><kv_pair><kv_list>
(kv_pair>::=<string>''<param>
<optional_whitespace>::=''|<whitespace>
<whitespace>::=<whitespace_char>|<whitespace><whitespace_char>
<whitespace_char>::=' '|'\t'|\r'
```

