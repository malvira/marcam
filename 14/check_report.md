# Independent check (tools/kit14.py)

Feed moves only (the tool change and dwells, about 1:03, come on top). F clamped at 4000. 'Z1 rule' with A limited to 21600 deg/min (the profile's figure, not measured) and with no A limit at all. 'A over the cap': moves on which A would turn faster than 3600 deg/min under the Z1 rule.

| file | feed moves | moves with Z and A | marcam's estimate | Z1 rule | Z1 rule, A unlimited | A over the cap | of them pure A | fastest A (deg/min) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 01_before_air.nc | 10195 | 10048 | 11:04.1 | 1:38.6 | 0:48.7 | 10064 | 16 | 76179 |
| 02_after_air.nc | 10195 | 10048 | 11:47.6 | 1:38.7 | 0:51.4 | 10048 | 0 | 68561 |

To read A's top rate from Studio's run time:
- 01_before_air.nc: A turns 31648 degrees on moves with Z and A; the other moves take 0:08.0. If those moves run at A's top rate, Studio's time less 1:03 less 0:08.0 is 31648 degrees over that rate.
- 02_after_air.nc: A turns 31648 degrees on moves with Z and A; the other moves take 0:08.1. If those moves run at A's top rate, Studio's time less 1:03 less 0:08.1 is 31648 degrees over that rate.
