# 0011: SQLite only (replaces 0005)

Date: 2026-12-19

## Decision
Odiseus stores its own state in SQLite only. PostgreSQL support is dropped from the plan.
This is only Odiseus's state; each app keeps whatever database it uses.

## Why
- Both audits found no workload that needs PostgreSQL for one home server.
- Two engines double migrations and tests before there is a single user.

## Cost
If a real need appears later, adding a second engine means a migration. Keep
database access behind one module so that stays possible.
