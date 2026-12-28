-- One schema per module. A module reads and writes only its own schema; the architecture check enforces it.
CREATE SCHEMA reference;
CREATE SCHEMA market_data;
CREATE SCHEMA trades;
CREATE SCHEMA positions;
CREATE SCHEMA margin;
CREATE SCHEMA limits;
CREATE SCHEMA day_cycle;
CREATE SCHEMA reports;
CREATE SCHEMA access;
CREATE SCHEMA notices;
