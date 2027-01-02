# 0029: Films and photos together in 6 GB, without finding faces

- Date: 2027-01-01
- Decided by Marcos, after trying it on a laptop of 6 GB that would not take both.

## Decision
When films and photos do not fit complete in a machine of 6 GB, the photos do without the part that
finds faces and things in them. Photos alone stay complete.

## Why
Both complete are counted as 6,000 MB, and in the lab the photos reached 3.5 GB while they arrived
with that search and 1.5 GB without it ([measures](../research/photo-backup.md)). The documentation
of Immich asks for 6 GB for itself, and says that 4 are enough without machine learning.

## Discarded
Installing everything with a warning (it may be slow or stop), and leaving it as it was.
