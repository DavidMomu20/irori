use std::collections::HashMap;

use anyhow::Result;

use crate::{SteamStore, scan};

impl SteamStore {
    pub(crate) async fn compute_remote_playtime(&self) -> Result<HashMap<String, u64>> {
        if (self.settings)().disable_playtime_sync {
            return Ok(HashMap::new());
        }
        let mut minutes = self.read_local_config().await?.playtime_minutes.clone();
        self.merge_bottle_playtime(&mut minutes).await?;
        let account_games = self.merged_account_games();
        let client = self.client_games();
        for game in account_games.iter().chain(client.games.iter()) {
            if game.playtime_minutes > 0 {
                let entry = minutes.entry(game.app_id.clone()).or_default();
                *entry = (*entry).max(game.playtime_minutes);
            }
        }
        Ok(minutes)
    }

    pub(crate) async fn compute_remote_last_played(&self) -> Result<HashMap<String, String>> {
        if (self.settings)().disable_playtime_sync {
            return Ok(HashMap::new());
        }
        let mut times = self.read_local_config().await?.last_played.clone();
        let horizon = scan::plausibility_horizon();
        let account_games = self.merged_account_games();
        let client = self.client_games();
        for game in account_games.iter().chain(client.games.iter()) {
            if scan::is_plausible_at(game.last_played, horizon) {
                let entry = times.entry(game.app_id.clone()).or_default();
                *entry = (*entry).max(game.last_played);
            }
        }
        Ok(times
            .into_iter()
            .filter_map(|(app, at)| {
                let at = i64::try_from(at).ok()?;
                let at = irori_core::util::rfc3339_from_unix(at)?;
                Some((app, at))
            })
            .collect())
    }
}
