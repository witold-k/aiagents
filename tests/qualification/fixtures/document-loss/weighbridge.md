# Weighbridge link specification, revision 3

A scale and a console communicate using ASCII application messages. Each frame consists of an uppercase message type, zero or more space-separated parameters, and a line feed. Keys and values are case sensitive. The first token identifies the entire message.

## Application message catalogue: console to scale

Table 1 defines the complete set of message types sent by the console. Each named row defines one complete application message.

<table><tr><th>Message type</th><th>Message description</th><th>Number of parameters</th><th>Parameters</th></tr>
<tr><td>POLL</td><td>Request a reading from the scale. The selector chooses the measurement.</td><td>1</td><td>mode=load or mode=service</td></tr>
<tr><td>ZERO</td><td>Request a new tare measurement.</td><td>0</td><td>None.</td></tr>
<tr><td>CLEAR</td><td>Clear the console display alarm.</td><td>0</td><td>None.</td></tr></table>

## Application message catalogue: scale to console

Table 2 defines the complete set of message types sent by the scale. Each named row defines one complete application message. Blank message-type cells can also contain editorial notes.

<table><tr><th>Message type</th><th>Message description</th><th>Number of parameters</th><th>Parameters</th></tr>
<tr><td>ACK</td><td>Acknowledge the tare request.</td><td>0</td><td>None.</td></tr>
<tr><td>READ</td><td>Return the requested reading in response to POLL. The response selector names the measurement.</td><td>1 minimum</td><td>kind=load or kind=service</td></tr>
<tr><td></td><td>When the console requests mode=load the scale must report gross mass in kilograms.</td><td></td><td>gross=decimal</td></tr>
<tr><td></td><td>Worked exchange: READ kind=load gross=147.5</td><td></td><td></td></tr>
<tr><td></td><td>When the console requests mode=service the scale may report service observations. The technician chooses the keys.</td><td></td><td></td></tr>
<tr><td></td><td>Maintenance note. The inspector records a paper ticket at the gate.</td><td></td><td>ticket=integer</td></tr>
<tr><td>CHECK</td><td>Report calibration offset. Negative and positive interior values are valid.</td><td>1</td><td>offset=&lt;integer -4 to 7&gt;</td></tr>
<tr><td>SPARE</td><td>Reserved for future use.</td><td></td><td></td></tr></table>

## Response forms

The load response begins with READ kind=load. The service response begins with READ kind=service. No observation is required in a service response. A service response has no gross mass field.
