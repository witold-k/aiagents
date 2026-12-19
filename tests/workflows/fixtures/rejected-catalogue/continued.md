Table 2-2. Message Types, Sender (A) (continued)

| Type | Description | No. of Parameter(s) | Name of the Parameters |
| --- | --- | --- | --- |
| q | EIRP Spectral Density (ESD) calculation information.The reporting interval of this message from the Antenna is configured with the ‘reportingInterval’ parameter of the ‘R’ message. This message from the antenna includes the data the modem needs for performing the calculation. The modem is expected to enforce the ESD limit at the antenna/radome output based on the ESDMax limit (esdMax), the symbol rate (Rs), modem output power, and RF chain gain information: esdMax = eirp - 10log(Rs / bandUnits)The calculated EIRP Spectral Density (ESD) is compared with ESD limit and modem transmission power is set accordingly.(Optional key value pairs)EIRP Spectral Density Maximum (esdMax)The current peak ESD of the antenna based on current skew angle, scan angle and so on. ESD maximum is the peak EIRP spectral density while in compliance with off-axis regulations such as FCC 25.218 and ETSI EN 303 978.Units are dBW/bandUnits, where bandUnits is itself specified below. IfbandUnitsis not specified, the bandwidth units are assumed to be 1Mhz.G/T (gt)The current value of G/T in dB/K based on pointing angle. For mechanically steered antennas, this will usually be a constant. For Electronically steered arrays, it will vary with scan angle.EIRP (eirp)The current maximum value of EIRP in dBW based on pointing angle. For mechanically steered antennas, this will usually be a constant. For Electronically steered arrays, it will vary with scan angle. This may not be the EIRP that is currently being transmitted due to modem backoff and other factorsBandwidth Units(bandUnits)Units of bandwidth for which the regulatory limit applies, that is, 40kHz, 400kHz, 1000kHz (1Mhz). If not specified, it is assumed that units of bandwidth is 1000kHz(1MHz)Examples,to select units of 400Khz, set bandUnits=400to select units of 1Mhz, set bandUnits=1000Skew Angle(skewAngle)(float degrees)Transceiver Temperature(transceiverTemperature)Transceiver temperature, required for accurately determining transceiver gain. Temperature is specified in degrees Celcius. | 2(minimum) | (optional)esdMax=&lt;float dBW/bandUnits>gt=&lt;float dB/K>eirp=&lt;float dBW>bandUnits=&lt;int kHz>skewAngle=&lt;float degrees>transceiverTemperature=&lt;float degrees> |

Table 2-2. Message Types, Sender (A) (continued)

| Type Description | N <sub>Pa</sub>o<sub>r</sub>.<sub>a</sub> o<sub>m</sub>f<sub>eter</sub>(s) Name of the Parameters |
| --- | --- |
| Transceiver Power (transceiverPower) | transceiverPower=&lt;float |
| Transceiver power detector reading, in dB. | dB> |
| Antenna Azimuth (antennaAz) |  |
| Azimuth. Useful for determining the radome loss, if not | antennaAz=&lt;float degrees> |
| constant, in degrees. |  |
| Antenna Elevation (antennaEl) |  |
| Elevation. Useful for determining radome loss, if not constant, | antennaEl=&lt;float degrees> |
| in degrees. |  |
| r Reference frequency required for BUC and LNB. | 2 int frequency MHz |
| Frequency is in MHz. | string Reference Used By: R, T, |
| Reference required to be present on Rx (R), Tx (T) or | or B (for example,"r 10 B") |
| both (B) |  |