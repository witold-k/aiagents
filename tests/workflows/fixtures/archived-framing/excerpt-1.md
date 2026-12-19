## 2.1 Introduction

OpenAMIP is intended to be simple and flexible. Communications are in the form of messages that are readable ASCII characters. A message consists of one or more space-separated variable-length fields. The command is terminated by a new line **&lt;lf&gt;** character or by the **&lt;cr&gt;&lt;lf&gt;** sequence.

The first field is a message type, a single alphabetic character in the standard command set. Each type of message requires a minimum number of parameters. The last parameter may optionally be separated from the new line by a comment that begins with a #. The # can be followed by a string containing any characters other than a new line.

The OpenAMIP protocol is a peer protocol: neither side is the master. The messages are sent through any of the several lower-level protocols, such as HTTP, TCP/IP over a LAN, UDP over a LAN, or using a high-speed serial connection.

For broadest compatibility, most parameters, and the ability to use the parameters, is optional. Naturally, any unsupported parameter may result in an unsupported result, but basic operation should function. Owing to the evolution of the standard, mandatory and optional legacy parameters are not named, whereas more recently defined parameters are in keyvalue pair format. When transmitting a parameter list, no mandatory parameters may be omitted from the beginning or the middle of the list, although optional unnamed parameters or key-value parameters may be omitted.

Because the unnamed parameters are not named, the receiving device can only distinguish parameters from each other by their sequence. This requirement does not apply to parameters specified as key-value pairs: for these, parameters are named, and may be selectively excluded.

