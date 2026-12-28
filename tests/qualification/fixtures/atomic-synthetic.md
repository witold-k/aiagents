# Station telemetry

An archived inspection recorded Reset.Local. This note explains the old station setup.
The current controller and sensor exchange the records described in the following sections.

## Sensor to controller

<table>
<tr><th>Record</th><th>Encoding and use</th></tr>
<tr><td rowspan="2">Sensor.Readout</td><td>temperature is required and uses kelvin.</td></tr>
<tr><td>If the sensor is uncalibrated, quality is mandatory.</td></tr>
<tr><td>Unused.12</td><td>Reserved. Do not send.</td></tr>
</table>

## Controller to sensor

Reset.Remote is a current command sent by the controller.
It accepts an optional delay in seconds. When delay is omitted, the sender uses 2 seconds.
The receiver may also tolerate a missing delay.

### Worked example

A trace may display reset.remote with delay 9. This example does not declare a message.

## Shared rules

Each record ends with LF.
If operating in maintenance mode, omit the extension.
The term sample could refer to a stored sample or a reading. Its maximum size is unspecified.
