-- Migration 0022 (V1.9): settings of the link previews (F398, F399).

-- `enabled` of `[link_previews]`: are the previews loaded, written, sent
-- and served? Disabling erases nothing (F399).
ALTER TABLE settings ADD COLUMN link_previews TEXT NOT NULL DEFAULT 'enabled'
    CHECK (link_previews IN ('enabled', 'disabled'));

-- `allowed_domains` and `blocked_domains` of `[link_previews]`: a domain
-- stands for itself and its subdomains. Lowercase ASCII, without a final
-- dot, at least two labels (checked by the server before writing); each
-- domain once per list, 100 per list at most; `position` keeps the order
-- of the file and of the client.
CREATE TABLE link_preview_domains (
    list      TEXT NOT NULL CHECK (list IN ('allowed', 'blocked')),
    position  INTEGER NOT NULL CHECK (position BETWEEN 0 AND 99),
    domain    TEXT NOT NULL CHECK (length(domain) BETWEEN 3 AND 253
                                   AND domain = lower(domain)
                                   AND domain NOT LIKE '%.'
                                   AND instr(domain, '.') > 0),
    PRIMARY KEY (list, position),
    UNIQUE (list, domain)
) STRICT;
