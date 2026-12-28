-- Cross margin is agreed with the clearing corporation for each account, so nobody has it until the desk says so.
ALTER TABLE reference.broker_account ADD COLUMN has_cross_margin boolean NOT NULL DEFAULT false;
