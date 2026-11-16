-- A mailbox can forward copies of its incoming mail to other addresses (local or external).
-- `forward_keep_copy`: also deliver to the mailbox itself (off = only the targets get it).
-- Without targets the mailbox delivers to itself, whatever `forward_keep_copy` says.
ALTER TABLE mailboxes
    ADD COLUMN forward_to TEXT[] NOT NULL DEFAULT '{}',
    ADD COLUMN forward_keep_copy BOOLEAN NOT NULL DEFAULT TRUE;
