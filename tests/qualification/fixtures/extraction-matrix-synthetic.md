# Sensor bus commands

## Reading reports

The probe sends `Sample.X` with exactly one signed integer argument named `reading`.
The reading is expressed in millikelvin. The sender must always supply it.
Example: `Sample.X 21000`.

The probe sends `sample.X` with exactly one argument named `state`.
Its only valid values are `low` and `high`. The sender must always supply it.
Example: `sample.X high`.

## Diagnostic appendix

The note `Sample.X 100` shows the notation. It establishes no fixed reading or limit.
One illustration uses `sample.X medium`. Illustrations do not revise the closed value list.
