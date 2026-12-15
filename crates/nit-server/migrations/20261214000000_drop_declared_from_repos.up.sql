-- Every repo is declared in the config now (`nit repo add` is gone), so
-- whether one is says nothing.
ALTER TABLE repos DROP COLUMN declared;
