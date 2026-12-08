-- Whether the sender's owner relation of a report stands written in the account service's relation store: a
-- report sent from now on is kept once it is written, and one kept before is written by the pass at start.
ALTER TABLE reports ADD COLUMN owner_written INTEGER NOT NULL DEFAULT 0;
