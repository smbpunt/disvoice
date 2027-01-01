//! Tagline and links of a profile (F293, F294), and the parts enabled by
//! the server (F312), migration 0015.

use disvoice_protocol::{
    FeatureState, LinkHandle, LinkSite, ProfileFeatures, ProfileLink, ProfileLinks, Tagline, UserId,
};
use rusqlite::params;

use super::{SqliteStore, decode, id_to_sql};
use crate::profile::{ProfileFeaturesWriter, ProfilePartsReader, ProfilePartsWriter};
use crate::storage::StoreError;

/// Word of a site in `profile_links.site`.
fn site_to_sql(site: LinkSite) -> &'static str {
    match site {
        LinkSite::Github => "github",
        LinkSite::Gitlab => "gitlab",
        LinkSite::Twitch => "twitch",
        LinkSite::Youtube => "youtube",
        LinkSite::X => "x",
        LinkSite::Bluesky => "bluesky",
        LinkSite::Instagram => "instagram",
        LinkSite::Tiktok => "tiktok",
        LinkSite::Steam => "steam",
        LinkSite::Reddit => "reddit",
        LinkSite::Linkedin => "linkedin",
    }
}

fn site_from_sql(text: &str) -> Result<LinkSite, StoreError> {
    match text {
        "github" => Ok(LinkSite::Github),
        "gitlab" => Ok(LinkSite::Gitlab),
        "twitch" => Ok(LinkSite::Twitch),
        "youtube" => Ok(LinkSite::Youtube),
        "x" => Ok(LinkSite::X),
        "bluesky" => Ok(LinkSite::Bluesky),
        "instagram" => Ok(LinkSite::Instagram),
        "tiktok" => Ok(LinkSite::Tiktok),
        "steam" => Ok(LinkSite::Steam),
        "reddit" => Ok(LinkSite::Reddit),
        "linkedin" => Ok(LinkSite::Linkedin),
        other => Err(StoreError::Corrupt(format!("unknown link site: {other}"))),
    }
}

/// Word of a part state in `settings.profile_*` and `settings.direct_*`.
pub(super) fn feature_to_sql(state: FeatureState) -> &'static str {
    match state {
        FeatureState::Enabled => "enabled",
        FeatureState::Disabled => "disabled",
    }
}

pub(super) fn feature_from_sql(text: &str) -> Result<FeatureState, StoreError> {
    match text {
        "enabled" => Ok(FeatureState::Enabled),
        "disabled" => Ok(FeatureState::Disabled),
        other => Err(StoreError::Corrupt(format!(
            "unknown feature state: {other}"
        ))),
    }
}

/// Direct messages and groups enabled, from `direct_messages` and
/// `direct_groups` (F367).
pub(super) fn direct_from_sql(
    [messages, groups]: [String; 2],
) -> Result<crate::server_info::DirectFeatures, StoreError> {
    Ok(crate::server_info::DirectFeatures {
        messages: feature_from_sql(&messages)?,
        groups: feature_from_sql(&groups)?,
    })
}

/// Parts enabled, from `profile_photos`, `profile_links` and
/// `profile_taglines`, in this order.
pub(super) fn features_from_sql(
    [photos, links, taglines]: [String; 3],
) -> Result<ProfileFeatures, StoreError> {
    Ok(ProfileFeatures {
        photos: feature_from_sql(&photos)?,
        links: feature_from_sql(&links)?,
        taglines: feature_from_sql(&taglines)?,
    })
}

impl ProfilePartsReader for SqliteStore {
    fn tagline(&self, user: UserId) -> Result<Option<Tagline>, StoreError> {
        let tagline: Option<String> = self.connection.query_row(
            "SELECT tagline FROM users WHERE id = ?1",
            [id_to_sql(user)?],
            |row| row.get(0),
        )?;
        tagline.map(|text| decode(Tagline::new(text))).transpose()
    }

    fn links(&self, user: UserId) -> Result<ProfileLinks, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT site, handle FROM profile_links WHERE user_id = ?1 ORDER BY rank",
        )?;
        let rows = statement.query_map([id_to_sql(user)?], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut links = Vec::new();
        for row in rows {
            let (site, handle) = row?;
            links.push(ProfileLink {
                site: site_from_sql(&site)?,
                handle: decode(LinkHandle::new(handle))?,
            });
        }
        decode(ProfileLinks::new(links))
    }
}

impl ProfilePartsWriter for SqliteStore {
    fn write_tagline(&mut self, user: UserId, tagline: Option<&Tagline>) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE users SET tagline = ?2 WHERE id = ?1",
            params![id_to_sql(user)?, tagline.map(Tagline::as_str)],
        )?;
        Ok(())
    }

    fn write_links(&mut self, user: UserId, links: &ProfileLinks) -> Result<(), StoreError> {
        let user = id_to_sql(user)?;
        // Savepoint: the list is replaced whole or not at all, alone or
        // within the transaction of a caller.
        let transaction = self.connection.savepoint()?;
        transaction.execute("DELETE FROM profile_links WHERE user_id = ?1", [user])?;
        for (rank, link) in (0_i64..).zip(links.as_slice()) {
            transaction.execute(
                "INSERT INTO profile_links (user_id, rank, site, handle)
                 VALUES (?1, ?2, ?3, ?4)",
                params![user, rank, site_to_sql(link.site), link.handle.as_str()],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }
}

impl crate::direct::DirectFeaturesWriter for SqliteStore {
    fn set_direct_features(
        &mut self,
        features: crate::server_info::DirectFeatures,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE settings SET direct_messages = ?1, direct_groups = ?2 WHERE id = 1",
            [
                feature_to_sql(features.messages),
                feature_to_sql(features.groups),
            ],
        )?;
        Ok(())
    }

    fn set_direct_keep(&mut self, keep: disvoice_protocol::Retention) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE settings SET direct_keep = ?1 WHERE id = 1",
            [super::channel_settings::retention_to_sql(keep)],
        )?;
        Ok(())
    }
}

impl ProfileFeaturesWriter for SqliteStore {
    fn set_profile_features(&mut self, features: ProfileFeatures) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE settings SET profile_photos = ?1, profile_links = ?2, profile_taglines = ?3
             WHERE id = 1",
            [
                feature_to_sql(features.photos),
                feature_to_sql(features.links),
                feature_to_sql(features.taglines),
            ],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{PublicKey, Timestamp};

    use super::*;
    use crate::auth::login::UserWriter;

    fn link(site: LinkSite, handle: &str) -> ProfileLink {
        ProfileLink {
            site,
            handle: LinkHandle::new(handle).unwrap(),
        }
    }

    fn store_with_alice() -> (SqliteStore, UserId) {
        let mut store = SqliteStore::open_in_memory().unwrap();
        let nickname = disvoice_protocol::Nickname::new("alice").unwrap();
        let key = PublicKey::from_bytes([1; 32]);
        let alice = store.create_user(&key, &nickname, Timestamp(1)).unwrap().id;
        (store, alice)
    }

    #[test]
    fn a_tagline_is_written_read_and_removed() {
        let (mut store, alice) = store_with_alice();
        assert_eq!(store.tagline(alice).unwrap(), None);
        let tagline = Tagline::new("é".repeat(100)).unwrap();
        store.write_tagline(alice, Some(&tagline)).unwrap();
        assert_eq!(store.tagline(alice).unwrap(), Some(tagline));
        store.write_tagline(alice, None).unwrap();
        assert_eq!(store.tagline(alice).unwrap(), None);
    }

    /// Every site of the list goes through the database; the order chosen
    /// is kept.
    #[test]
    fn links_keep_their_order_and_every_site() {
        let (mut store, alice) = store_with_alice();
        assert_eq!(store.links(alice).unwrap(), ProfileLinks::default());
        let sites = [
            LinkSite::Github,
            LinkSite::Gitlab,
            LinkSite::Twitch,
            LinkSite::Youtube,
            LinkSite::X,
            LinkSite::Bluesky,
            LinkSite::Instagram,
            LinkSite::Tiktok,
            LinkSite::Steam,
            LinkSite::Reddit,
            LinkSite::Linkedin,
        ];
        for chunk in sites.chunks(5) {
            let links: Vec<ProfileLink> = chunk.iter().rev().map(|s| link(*s, "a.b_c-d")).collect();
            let links = ProfileLinks::new(links).unwrap();
            store.write_links(alice, &links).unwrap();
            assert_eq!(store.links(alice).unwrap(), links);
        }
        store.write_links(alice, &ProfileLinks::default()).unwrap();
        assert_eq!(store.links(alice).unwrap(), ProfileLinks::default());
    }

    #[test]
    fn the_parts_enabled_are_written_and_read() {
        let mut store = SqliteStore::open_in_memory().unwrap();
        let features = |store: &SqliteStore| {
            store
                .connection
                .query_row(
                    "SELECT profile_photos, profile_links, profile_taglines FROM settings",
                    [],
                    |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?]),
                )
                .map(|row| features_from_sql(row).unwrap())
        };
        store
            .connection
            .execute(
                "INSERT INTO settings (id, name, created_at) VALUES (1, 's', 0)",
                [],
            )
            .unwrap();
        assert_eq!(features(&store).unwrap(), ProfileFeatures::default());
        let changed = ProfileFeatures {
            photos: FeatureState::Disabled,
            links: FeatureState::Enabled,
            taglines: FeatureState::Disabled,
        };
        store.set_profile_features(changed).unwrap();
        assert_eq!(features(&store).unwrap(), changed);
    }
}
