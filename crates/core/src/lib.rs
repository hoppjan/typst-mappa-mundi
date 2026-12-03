//! Offline vector map engine: PMTiles basemaps and GeoJSON overlays rendered
//! to SVG for Typst documents.
//!
//! Attribution note: the map data rendered from PMTiles extracts is usually
//! © OpenStreetMap contributors, ODbL. Rendering it must keep that
//! attribution visible (see the SVG renderer).

pub mod basemap;
pub mod geojson;
pub mod glyphpath;
pub mod mercator;
pub mod mvt;
pub mod pmtiles;
pub mod style;
pub mod svg;
pub mod viewport;

use std::fmt::Display;

#[derive(Debug, thiserror::Error)]
pub enum MapError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("map data error: {0}")]
    Data(String),
}

impl MapError {
    pub fn data(message: impl Display) -> Self {
        Self::Data(message.to_string())
    }
}
