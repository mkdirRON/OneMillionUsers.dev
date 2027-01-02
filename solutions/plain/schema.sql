-- "who" is person:<name> or group:<name>, as in the API contract.
CREATE TABLE members (who text, in_group text, PRIMARY KEY (who, in_group));
CREATE TABLE viewers (folder text, who text, PRIMARY KEY (folder, who));
CREATE TABLE files (file text PRIMARY KEY, folder text NOT NULL);
