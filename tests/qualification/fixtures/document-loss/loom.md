# Loom observation protocol

The supervisor sends a Call record to the operator. The operator sends a Return record to the supervisor. Records contain a label and space-separated key=value fields. A newline ends a record.

## Supervisor to operator

<table><tr><th>Label</th><th>Description</th><th>Fields</th></tr>
<tr><td>Call</td><td>Request the operator's measurements.</td><td>sample=warp or sample=dye</td></tr></table>

## Operator to supervisor

<table><tr><th>Label</th><th>Description</th><th>Fields</th></tr>
<tr><td>Return</td><td>The operator sends a Return in response to Call. The reply key selects the requested sample.</td><td>reply=warp or reply=dye</td></tr>
<tr><td></td><td>Warp response. When the request is sample=warp the operator must report thread tension in newtons.</td><td>tension=decimal</td></tr>
<tr><td></td><td>Worked exchange: Return reply=warp tension=12.5</td><td></td></tr>
<tr><td></td><td>Dye response. When the request is sample=dye the operator may supply observations. The dyer chooses the keys.</td><td></td></tr>
<tr><td></td><td>Bell command. Ring the loom bell at the requested hour.</td><td>hour=integer</td></tr>
<tr><td>Spare</td><td>Reserved.</td><td></td></tr></table>

## Independently printed reply forms

The warp response uses Return reply=warp. The dye response uses Return reply=dye. An absent dye observation is permitted.
