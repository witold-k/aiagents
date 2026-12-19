## 2.8 Examples

This section is intended to describe the purpose of each message. The formal syntax and semantics are described in later sections. Note that the messages here make use of the "comment" syntax. It is unlikely that operational implementations of the protocol will ever transmit messages with comments, but they are useful in descriptive documents such as this one and in test scripts. Typically, implementations of the receive side of the protocol will properly detect and ignore comments.

The modem must be able to convey all of the information needed by the controller to describe a satellite. This must be sufficient for the controller to identify the satellite and to command the controller to find the satellite.

## 2.8.1 Messages from Modem to Antenna Controller

"Keepalive" messages are sent to the modem regularly to ensure that communications connectivity with the controller are not lost.

```txt
A 10 # Alive: Antenna should resend status "s" every N seconds.
B 18000.500 28000.500 rx2=18200 rx3=18500.750 tx2=28000.625
tx3=28000.750 # "Beat Frequency" for installation with 3 LNBs and 3 BUCs
```

```txt
F time=1293537618 # execute F on Jan 1 2021 12:00 AM UTC
G # Use the recent S/O, P, B, R, X and H parameters to indicate whether blockage will result. Expect 'g' response from antenna with result.
G time=1293537618 # Same as above, except antenna will report on whether antenna will be blocked at time=1293537618. Expect 'g' response with result.
H 1123.321 0.256 rof=1.05# Hunt: floating point center frequency and bandwidth in MHz.
```

The modem informs the controller when the modem has detected the downstream carrier:

```txt
I iDirect 5100 # ID: modem manufacturer and type strings.
K 45 15 # sKew: maximum and minimum skew. The antenna controller must disable transmission when outside these angles (in degrees). This is typically used with non-circular apertures.
L 1 1 networkStatus=online # Lock status: Rx locked (1 is locked, 0 is unlocked), Tx OK (1 means antenna MAY transmit; 0 means antenna MUST NOT transmit). Modem may optionally indicate its network status.
M txMuteState=enable # Modem explicitly commands antenna to MUTE transmit. This takes precedence over any default action taken as a result of L x 0 command.
```

N antennaTestMode=stow # Non Track Test mode.. No transmission. The antenna should be placed in a state to aimed away from the geosynchronous arc. This is intended to support installation tests such as power measurements. An optional antennaTestMode may be specified.

O 1 25544U 98067A 08264.51782528 -.00002182 00000-0 -11606-4 0 2927 2 25544 51.6416 247.4627 0006703 130.5360 325.0288 15.72125391563537 ISS (ZARYA) #TLE string including the Title Line (Satellite Name)

P L R #Polarization: H, V, L or R for Rx and Tx, respectively.

P L R rx2=R tx2=L #Polarization: system with multiple Rx and/or Tx devices.

R regulatoryRegime=FCCMEO reportingInterval=2 #Regulatory Regime: Modem informs antenna that FCC MEO Tx ESD limits apply, requests antenna to report values required to adjust power every 2 seconds. Antenna reports those values back via the ‘q’ message.

S -20.1 1.0 3.5 # GEO Satellite longitude: All parameters are floating point degrees, "-" is West. Wander in latitude is 1.0. Polarization skew 3.5.

T 1450 4.5 # Transmit frequency: The modem intends to transmit at this L-Band frequency and bandwidth.

V B 2 rx2=1 tx2=1 # Command supported: Modem indicates to Antenna that it supports the ‘B’ command, with two unnamed parameters along with the keys identified, rx2 and tx2.

## The modem requests periodic location information:

W 1 # Where: Antenna should send "w" location report every N seconds.

X nid=1234 # Xtra string: vendor-specific string for antenna controller.

Y extCmd=getConfigB #Modem requests the Antenna send BUC and LNB configuration options. Antenna responds with ‘y replyTo=getConfigB’, followed by configuration information.

Y extCmd=getConfigP #Modem requests the Antenna send Polarization configuration options. Antenna responds with ‘y replyTo=getConfigP’, followed by configuration information.

## 2.8.2 Messages from Antenna Controller to Modem
