-- Migration 0029 (V1.16): roles, the rights they give on the server, and who
-- has them (F592 to F598). `position` orders them, the highest first. The
-- three built-in roles have no parent, every other one has.
CREATE TABLE roles (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT NOT NULL,
    name_key    TEXT NOT NULL UNIQUE,
    kind        TEXT NOT NULL CHECK (kind IN ('admin', 'visitor', 'everyone', 'custom')),
    color       TEXT NOT NULL CHECK (color IN ('white', 'blue', 'green', 'purple', 'pink',
                                               'orange', 'turquoise', 'yellow', 'gray')),
    parent_id   INTEGER REFERENCES roles(id),
    position    INTEGER NOT NULL,
    CHECK ((kind = 'custom') = (parent_id IS NOT NULL))
) STRICT;

CREATE UNIQUE INDEX roles_built_in ON roles (kind) WHERE kind <> 'custom';

-- Rights that a role gives by itself; those of its parents add up.
CREATE TABLE role_rights (
    role_id     INTEGER NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
    right       TEXT NOT NULL CHECK (right IN ('manage_channels', 'moderate_messages',
                    'moderate_voice', 'manage_members', 'give_roles', 'manage_gifs',
                    'see_members')),
    PRIMARY KEY (role_id, right)
) STRICT, WITHOUT ROWID;

-- Roles given by hand, by public key: an admin of the configuration file may
-- never have connected. The visitors and everyone have no line.
CREATE TABLE role_holders (
    public_key  BLOB NOT NULL CHECK (length(public_key) = 32),
    role_id     INTEGER NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
    given_at    INTEGER NOT NULL,
    PRIMARY KEY (public_key, role_id)
) STRICT, WITHOUT ROWID;

CREATE INDEX role_holders_by_role ON role_holders (role_id);

INSERT INTO roles (id, name, name_key, kind, color, parent_id, position) VALUES
    (1, 'Admin', 'admin', 'admin', 'orange', NULL, 0),
    (2, 'Visiteur', 'visiteur', 'visitor', 'gray', NULL, 2),
    (3, 'Tout le monde', 'tout le monde', 'everyone', 'white', NULL, 3),
    (4, 'Membre', 'membre', 'custom', 'blue', 3, 1);

INSERT INTO role_rights (role_id, right) VALUES (4, 'see_members');

-- The admins stay admins; the others become visitors (X193).
INSERT INTO role_holders (public_key, role_id, given_at)
    SELECT public_key, 1, added_at FROM admin_keys;

DROP TABLE admin_keys;
