# Archive cabinet interface

## Desk to cabinet

The desk transmits one line per request. A line consists of the complete
request identifier followed by a line feed. Requests take no arguments.
Table 1 lists the identifiers the desk can transmit.

Table 1. Desk requests

| Identifier | Meaning |
| --- | --- |
| UNLATCH | Ask the cabinet to release the drawer. |

### Page footer

Table 1. Desk requests (continued)

| Identifier | Meaning |
| --- | --- |
| SEAL | Ask the cabinet to secure the drawer. |

## Cabinet to desk

The cabinet sends a NOTICE line followed by a space, one field value and a
line feed. Table 2 identifies the complete message.

Table 2. Cabinet messages

| Identifier | Meaning |
| --- | --- |
| NOTICE | Report a change to the drawer state. |

The following codes are values of the field inside NOTICE.

| Identifier | Meaning |
| --- | --- |
| SEAL | The drawer is secure. |
| AJAR | The drawer is open. |

The role of this surviving fragment is unknown. Its introduction is missing.

| Label | Printed number |
| --- | --- |
| SLIP | 32 |
