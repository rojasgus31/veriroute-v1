pub mod presets;
pub mod registry;
pub mod seed_catalog;
pub mod ssrf_guard;

use app_db::DbError;
use thiserror::Error;

pub use presets::{
    add_models_to_provider, preset, provider_presets, prune_missing_models, ProviderPreset,
};
pub use registry::{
    register_external_provider, select_best_route, select_best_route_from_db, ModelListingInput,
    RegisterProviderInput, RouteCandidate, INITIAL_EXTERNAL_TRUST_SCORE, MIN_ROUTABLE_TRUST_SCORE,
};
pub use seed_catalog::{
    free_demo_catalog, retire_stale_seed_models, seed_database, SeedModelSpec, SeedProviderSpec,
    RETIRED_SEED_UPSTREAM_IDS,
};
pub use ssrf_guard::{validate_provider_endpoint, EndpointPolicy, ValidatedEndpoint};

#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("SSRF guard blocked endpoint: {0}")]
    SsrfBlocked(String),

    #[error("invalid endpoint URL: {0}")]
    InvalidEndpoint(String),

    #[error("provider validation error: {0}")]
    Validation(String),

    #[error("no eligible inference route: {0}")]
    NoEligibleRoute(String),

    #[error("database error: {0}")]
    Db(#[from] DbError),

    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}
