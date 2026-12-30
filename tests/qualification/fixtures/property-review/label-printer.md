# Label printer messages

The desk and printer exchange case-sensitive ASCII lines. The first token identifies the message. Single spaces separate tokens. A line ends with a line feed.

## Desk to printer

The desk can transmit the messages in this table.

<table><tr><th>Message type</th><th>Description</th><th>Parameter count</th><th>Parameters in wire order</th></tr>
<tr><td>SIZE</td><td>Set the width, then the number of copies.</td><td>2</td><td>float width, integer copies</td></tr>
<tr><td>LOAD</td><td>Choose paper tray (tray) and label stock (stock). Each key accepts a printer-specific value.</td><td>0 minimum</td><td>(optional)tray=stock=</td></tr>
<tr><td>PROOF</td><td>If the preview is enabled, choose zoom (zoom) and palette (palette).</td><td>0 minimum</td><td>(optional)zoom=palette=</td></tr>
</table>

## Printer to desk

The printer can transmit the messages in this table.

<table><tr><th>Message type</th><th>Description</th><th>Parameter count</th><th>Parameters in wire order</th></tr>
<tr><td>READY</td><td>Report that the printer can receive work.</td><td>0</td><td>None.</td></tr>
<tr><td>FEED</td><td>Report paper tray (Tray) and label stock (Stock).</td><td>0 minimum</td><td>(optional)tray=stock=</td></tr>
</table>
