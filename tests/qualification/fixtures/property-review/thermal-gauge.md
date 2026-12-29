# Thermal gauge serial interface

A controller and a gauge exchange case-sensitive ASCII frames. The first token identifies the message. Spaces separate the remaining tokens. Every frame ends with a line feed.

## Controller to gauge

The following table defines all controller messages.

<table><tr><th>Message type</th><th>Purpose</th><th>Parameter count</th><th>Parameters in wire order</th></tr>
<tr><td>START</td><td>Start collecting readings.</td><td>0</td><td>None.</td></tr>
<tr><td>TRIM</td><td>Calibrate the gauge. The meter reports its status separately.</td><td>3</td><td>float input reference in volts, measured at input float reference load in amps, measured under load signed calibration state with product specific interpretation</td></tr>
<tr><td>SET</td><td>Configure a control value.</td><td>1</td><td>offset=&lt;integer -4 to 7&gt;</td></tr>
<tr><td>MODE</td><td>Use the fast setting only when a high-resolution probe is fitted.</td><td>1 minimum</td><td>mode={normal,fast}; if mode=fast and a high-resolution probe is fitted, supply depth=&lt;integer 1 to 5&gt;.</td></tr>
</table>

## Gauge to controller

The following table defines all gauge messages.

<table><tr><th>Message type</th><th>Purpose</th><th>Parameter count</th><th>Parameters in wire order</th></tr>
<tr><td>ACK</td><td>Confirm the last command.</td><td>0</td><td>None.</td></tr>
<tr><td>VALUE</td><td>The first value is the current draw. The second value is the input potential. The status has equipment-specific meaning.</td><td>3</td><td>float current draw in amps, measured under load float input potential in volts, measured at input equipment status with product specific interpretation</td></tr>
<tr><td>NOTE</td><td>Free-form maintenance note. Example: NOTE offset=6.</td><td>1</td><td>text note</td></tr>
</table>
