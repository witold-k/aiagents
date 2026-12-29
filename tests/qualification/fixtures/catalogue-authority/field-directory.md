# Workshop counter interface

## Console to counter

The console sends the current messages listed in Table 1. Each frame starts
with the case-sensitive message identifier and ends with a line feed. Spaces
separate the identifier from the payload and separate payload fields.

<table>
<caption>Table 1. Current console messages</caption>
<tr><th>Message</th><th>Description</th><th>Parameter count</th><th>Parameters</th></tr>
<tr><td>READ</td><td>Ask the counter for the current reading.</td><td>0</td><td></td></tr>
<tr><td>STATE</td><td>Choose the counter display state.</td><td>1</td><td>state=awake|asleep</td></tr>
<tr><td>SPARE</td><td>Reserved</td><td></td><td></td></tr>
</table>

The parameter directory below defines data carried inside messages. Its names
are field identifiers that appear inside message payloads.

<table>
<caption>Table 2. Field directory for payloads</caption>
<tr><th>Identifier</th><th>Meaning</th><th>Value type</th></tr>
<tr><td>STATE</td><td>State printed in the reading payload.</td><td>Text: running, stopped.</td></tr>
<tr><td>ALARM</td><td>Alarm description inside the reading payload.</td><td>Text.</td></tr>
</table>

## Counter to console

The counter sends the response in Table 3. The frame uses the same separators
and line feed as the console messages.

<table>
<caption>Table 3. Current counter responses</caption>
<tr><th>Message</th><th>Description</th><th>Parameter count</th><th>Parameters</th></tr>
<tr><td>REPORT</td><td>Supply the current reading after receiving READ.</td><td>1</td><td>count=&lt;integer&gt;</td></tr>
</table>

An illustrative exchange is `READ` followed by `REPORT count=23`.
