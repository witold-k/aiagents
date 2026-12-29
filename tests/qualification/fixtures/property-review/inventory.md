# Inventory terminal exchange

Frames use exact uppercase selectors and a line feed. Spaces separate fields. A terminal sends commands to a counter. The counter sends notices to the terminal.

## Commands from terminal to counter

<table><tr><th>Selector</th><th>Definition</th><th>Fields</th><th>Payload</th></tr>
<tr><td>QUERY</td><td>Request the bin stock count.</td><td>0</td><td>None.</td></tr>
<tr><td>SET</td><td>Set the maximum bin capacity.</td><td>1</td><td>capacity=&lt;integer 1 to 99&gt;</td></tr>
<tr><td>RESET</td><td>Clear the count.</td><td>0</td><td>None.</td></tr>
</table>

## Notices from counter to terminal

<table><tr><th>Selector</th><th>Definition</th><th>Fields</th><th>Payload</th></tr>
<tr><td>TOTAL</td><td>Each float reports a measured mass. A check value follows.</td><td>3</td><td>decimal net mass in kilograms, measured after unpacking decimal gross mass in grams, measured with packaging check value with product specific interpretation</td></tr>
<tr><td>STATE</td><td>Keep the original current state. Example: STATE capacity=10.</td><td>1</td><td>text state</td></tr>
</table>
