use std::str;

use serde::{Deserialize, Serialize};
use serde_with::serde_as;

// BSON datetimes are whole milliseconds. bson 3.1 converts jiff 0.2 only,
// so this truncates a jiff 1 timestamp the same way chrono did.
serde_with::serde_conv!(
    BsonTimestamp,
    jiff::Timestamp,
    |timestamp: &jiff::Timestamp| bson::DateTime::from_millis(timestamp.as_millisecond()),
    |date: bson::DateTime| -> Result<jiff::Timestamp, String> {
        jiff::Timestamp::from_millisecond(date.timestamp_millis())
            .map_err(|error| error.to_string())
    }
);

#[derive(Deserialize)]
pub struct HueBridge {
    pub internalipaddress: String,
}

#[derive(Deserialize, Debug)]
pub struct Metadata {
    pub name: String,
}

#[derive(Deserialize, Debug)]
pub struct Service {
    pub rid: String,
    pub rtype: String,
}

#[derive(Deserialize, Debug)]
pub struct Device {
    pub metadata: Metadata,
    pub services: Vec<Service>,
}

#[derive(Deserialize, Debug)]
pub struct DeviceList {
    pub data: Vec<Device>,
}

#[derive(Deserialize, Debug)]
pub struct TemperatureReport {
    pub changed: jiff::Timestamp,
    pub temperature: f32,
}

#[derive(Deserialize, Debug)]
pub struct Temperature {
    pub temperature_report: TemperatureReport,
}

#[derive(Deserialize, Debug)]
pub struct HueTemperatureData {
    pub id: String,
    pub temperature: Temperature,
}

#[derive(Deserialize, Debug)]
pub struct HueTemperatureList {
    pub data: Vec<HueTemperatureData>,
}

#[serde_as]
#[derive(Debug, Serialize, Deserialize)]
pub struct TemperatureData {
    pub device_name: String,
    #[serde_as(as = "BsonTimestamp")]
    pub timestamp: jiff::Timestamp,
    pub online: bool,
    pub temperature: f32,
    pub humidity: f32,
}

#[derive(Debug, Deserialize)]
pub struct NestCredentials {
    pub client_id: String,
    pub client_secret: String,
    pub refresh_token: String,
    pub project_id: String,
}

#[derive(Debug, Deserialize)]
pub struct NestTokenResponse {
    pub access_token: String,
    pub expires_in: u32,
}

#[derive(Debug, Deserialize)]
pub struct NestDeviceList {
    #[serde(default)]
    pub devices: Vec<NestDevice>,
}

#[derive(Debug, Deserialize)]
pub struct NestDevice {
    #[serde(rename = "type")]
    pub device_type: String,
    pub traits: NestTraits,
    #[serde(default, rename = "parentRelations")]
    pub parent_relations: Vec<NestParentRelation>,
}

impl NestDevice {
    pub fn display_name(&self) -> String {
        if let Some(custom_name) = self
            .traits
            .info
            .as_ref()
            .map(|info| info.custom_name.trim())
            .filter(|name| !name.is_empty())
        {
            return custom_name.to_string();
        }

        if let Some(room_name) = self
            .parent_relations
            .iter()
            .map(|relation| relation.display_name.trim())
            .find(|name| !name.is_empty())
        {
            return format!("Nest ({room_name})");
        }

        "Nest Thermostat".to_string()
    }
}

#[derive(Debug, Deserialize)]
pub struct NestParentRelation {
    #[serde(rename = "displayName")]
    pub display_name: String,
}

#[derive(Debug, Deserialize)]
pub struct NestTraits {
    #[serde(default, rename = "sdm.devices.traits.Info")]
    pub info: Option<NestInfoTrait>,
    #[serde(default, rename = "sdm.devices.traits.Humidity")]
    pub humidity: Option<NestHumidityTrait>,
    #[serde(default, rename = "sdm.devices.traits.Connectivity")]
    pub connectivity: Option<NestConnectivityTrait>,
    #[serde(default, rename = "sdm.devices.traits.Temperature")]
    pub temperature: Option<NestTemperatureTrait>,
    #[serde(default, rename = "sdm.devices.traits.ThermostatHvac")]
    pub hvac: Option<NestThermostatHvacTrait>,
    #[serde(default, rename = "sdm.devices.traits.ThermostatMode")]
    pub thermostat_mode: Option<NestThermostatModeTrait>,
    #[serde(default, rename = "sdm.devices.traits.ThermostatEco")]
    pub thermostat_eco: Option<NestThermostatEcoTrait>,
    #[serde(default, rename = "sdm.devices.traits.ThermostatTemperatureSetpoint")]
    pub temperature_setpoint: Option<NestTemperatureSetpointTrait>,
}

#[derive(Debug, Deserialize)]
pub struct NestInfoTrait {
    #[serde(default, rename = "customName")]
    pub custom_name: String,
}

#[derive(Debug, Deserialize)]
pub struct NestHumidityTrait {
    #[serde(rename = "ambientHumidityPercent")]
    pub ambient_humidity_percent: f32,
}

#[derive(Debug, Deserialize)]
pub struct NestConnectivityTrait {
    pub status: String,
}

#[derive(Debug, Deserialize)]
pub struct NestTemperatureTrait {
    #[serde(rename = "ambientTemperatureCelsius")]
    pub ambient_temperature_celsius: f32,
}

/// `sdm.devices.traits.ThermostatHvac`. Absent status is not stored as `OFF`.
#[derive(Debug, Deserialize)]
pub struct NestThermostatHvacTrait {
    #[serde(default)]
    pub status: Option<String>,
}

/// `sdm.devices.traits.ThermostatMode`. Stored for a later usage page. Not drawn.
///
/// Nest sends `HEAT`, `COOL`, `HEATCOOL`, `HEAT_COOL`, or `OFF`.
#[derive(Debug, Deserialize)]
pub struct NestThermostatModeTrait {
    #[serde(default)]
    pub mode: Option<String>,
}

/// `sdm.devices.traits.ThermostatEco`. Eco is its own mode, not `OFF`.
///
/// Nest sends `MANUAL_ECO` or `OFF`. `ECO` is stored the same way when a device sends it.
/// While Eco is selected, this trait carries the heat and cool thresholds and
/// `ThermostatTemperatureSetpoint` does not.
#[derive(Debug, Deserialize)]
pub struct NestThermostatEcoTrait {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default, rename = "heatCelsius")]
    pub heat_celsius: Option<f32>,
    #[serde(default, rename = "coolCelsius")]
    pub cool_celsius: Option<f32>,
}

/// Active-mode targets from `sdm.devices.traits.ThermostatTemperatureSetpoint`.
/// A GET includes only the fields for the mode that is selected.
#[derive(Debug, Deserialize)]
pub struct NestTemperatureSetpointTrait {
    #[serde(default, rename = "heatCelsius")]
    pub heat_celsius: Option<f32>,
    #[serde(default, rename = "coolCelsius")]
    pub cool_celsius: Option<f32>,
}

/// The four thermostat fields that decide whether `heating_changes` gets a row.
#[derive(Clone, Debug, PartialEq)]
pub struct HeatingReading {
    pub hvac_status: String,
    pub mode: Option<String>,
    pub heat_celsius: Option<f32>,
    pub cool_celsius: Option<f32>,
}

/// One thermostat observation written to `heating_changes`.
///
/// A row is stored only when [`HeatingReading`] differs from the previous row.
/// `mode` and the setpoint fields are omitted when that poll's GET did not include them.
#[serde_as]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HeatingSample {
    pub device_name: String,
    #[serde_as(as = "BsonTimestamp")]
    pub timestamp: jiff::Timestamp,
    pub hvac_status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heat_celsius: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cool_celsius: Option<f32>,
}

impl HeatingSample {
    /// Build a sample from one thermostat device.
    ///
    /// Returns `None` when `ThermostatHvac` is absent or has no status.
    /// Does not invent `OFF`, and does not copy setpoint fields from any earlier sample.
    pub fn from_thermostat(device: &NestDevice, timestamp: jiff::Timestamp) -> Option<Self> {
        let status = device
            .traits
            .hvac
            .as_ref()
            .and_then(|hvac| hvac.status.as_deref())
            .map(str::trim)
            .filter(|status| !status.is_empty())?;

        let (mode, heat_celsius, cool_celsius) = match active_eco(device) {
            Some(eco) => (
                Some(eco.mode.to_string()),
                eco.heat_celsius,
                eco.cool_celsius,
            ),
            None => {
                let mode = device
                    .traits
                    .thermostat_mode
                    .as_ref()
                    .and_then(|mode| nonempty_trimmed(mode.mode.as_deref()))
                    .map(ToString::to_string);
                let heat_celsius = device
                    .traits
                    .temperature_setpoint
                    .as_ref()
                    .and_then(|setpoint| setpoint.heat_celsius);
                let cool_celsius = device
                    .traits
                    .temperature_setpoint
                    .as_ref()
                    .and_then(|setpoint| setpoint.cool_celsius);
                (mode, heat_celsius, cool_celsius)
            }
        };

        Some(Self {
            device_name: device.display_name(),
            timestamp,
            hvac_status: status.to_string(),
            mode,
            heat_celsius,
            cool_celsius,
        })
    }

    pub fn reading(&self) -> HeatingReading {
        HeatingReading {
            hvac_status: self.hvac_status.clone(),
            mode: self.mode.clone(),
            heat_celsius: self.heat_celsius,
            cool_celsius: self.cool_celsius,
        }
    }
}

pub const THERMOSTAT_TYPE: &str = "sdm.devices.types.THERMOSTAT";

struct ActiveEco<'a> {
    mode: &'a str,
    heat_celsius: Option<f32>,
    cool_celsius: Option<f32>,
}

fn nonempty_trimmed(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|text| !text.is_empty())
}

/// Eco in force. `OFF` and a blank mode leave the standard thermostat mode in place.
fn active_eco(device: &NestDevice) -> Option<ActiveEco<'_>> {
    let eco = device.traits.thermostat_eco.as_ref()?;
    let mode = nonempty_trimmed(eco.mode.as_deref()).filter(|mode| *mode != "OFF")?;
    Some(ActiveEco {
        mode,
        heat_celsius: eco.heat_celsius,
        cool_celsius: eco.cool_celsius,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(traits: serde_json::Value) -> Result<NestDevice, String> {
        let mut value = serde_json::json!({
            "name": "enterprises/project/devices/thermostat",
            "type": THERMOSTAT_TYPE,
            "parentRelations": [{ "displayName": "Living Room" }]
        });
        value["traits"] = traits;
        serde_json::from_value(value).map_err(|error| error.to_string())
    }

    fn require_sample(
        device: &NestDevice,
        timestamp: jiff::Timestamp,
    ) -> Result<HeatingSample, String> {
        HeatingSample::from_thermostat(device, timestamp)
            .ok_or_else(|| "expected a heating sample".to_string())
    }

    #[test]
    fn heating_sample_stores_mode_and_heat_setpoint_only() -> Result<(), String> {
        let parsed = device(serde_json::json!({
            "sdm.devices.traits.Info": { "customName": "Living Room Nest" },
            "sdm.devices.traits.ThermostatHvac": { "status": "HEATING" },
            "sdm.devices.traits.ThermostatMode": {
                "mode": "HEAT",
                "availableModes": ["HEAT", "OFF"]
            },
            "sdm.devices.traits.ThermostatTemperatureSetpoint": { "heatCelsius": 20.0 },
            "sdm.devices.traits.Temperature": { "ambientTemperatureCelsius": 19.4 },
            "sdm.devices.traits.Humidity": { "ambientHumidityPercent": 48.0 },
            "sdm.devices.traits.Connectivity": { "status": "ONLINE" }
        }))?;
        let timestamp = "2026-10-24T17:00:00Z"
            .parse::<jiff::Timestamp>()
            .map_err(|error| error.to_string())?;

        let sample = require_sample(&parsed, timestamp)?;

        assert_eq!(sample.device_name, "Living Room Nest");
        assert_eq!(sample.timestamp, timestamp);
        assert_eq!(sample.hvac_status, "HEATING");
        assert_eq!(sample.mode.as_deref(), Some("HEAT"));
        assert_eq!(sample.heat_celsius, Some(20.0));
        assert_eq!(sample.cool_celsius, None);

        let stored = serde_json::to_value(&sample).map_err(|error| error.to_string())?;
        assert_eq!(stored["hvac_status"], "HEATING");
        assert_eq!(stored["mode"], "HEAT");
        assert_eq!(stored["heat_celsius"], 20.0);
        assert!(stored.get("cool_celsius").is_none());
        Ok(())
    }

    #[test]
    fn cool_setpoint_is_not_copied_from_an_earlier_heat_sample() -> Result<(), String> {
        let heat = device(serde_json::json!({
            "sdm.devices.traits.Info": { "customName": "Living Room Nest" },
            "sdm.devices.traits.ThermostatHvac": { "status": "OFF" },
            "sdm.devices.traits.ThermostatMode": { "mode": "HEAT" },
            "sdm.devices.traits.ThermostatTemperatureSetpoint": { "heatCelsius": 21.5 }
        }))?;
        let cool = device(serde_json::json!({
            "sdm.devices.traits.Info": { "customName": "Living Room Nest" },
            "sdm.devices.traits.ThermostatHvac": { "status": "COOLING" },
            "sdm.devices.traits.ThermostatMode": { "mode": "COOL" },
            "sdm.devices.traits.ThermostatTemperatureSetpoint": { "coolCelsius": 24.0 }
        }))?;
        let now = jiff::Timestamp::now();

        let heat_sample = require_sample(&heat, now)?;
        let cool_sample = require_sample(&cool, now)?;

        assert_eq!(heat_sample.hvac_status, "OFF");
        assert_eq!(heat_sample.heat_celsius, Some(21.5));
        assert_eq!(heat_sample.cool_celsius, None);
        assert_eq!(cool_sample.hvac_status, "COOLING");
        assert_eq!(cool_sample.mode.as_deref(), Some("COOL"));
        assert_eq!(cool_sample.heat_celsius, None);
        assert_eq!(cool_sample.cool_celsius, Some(24.0));
        Ok(())
    }

    #[test]
    fn heatcool_keeps_both_setpoints() -> Result<(), String> {
        let parsed = device(serde_json::json!({
            "sdm.devices.traits.ThermostatHvac": { "status": "OFF" },
            "sdm.devices.traits.ThermostatMode": { "mode": "HEATCOOL" },
            "sdm.devices.traits.ThermostatTemperatureSetpoint": {
                "heatCelsius": 18.0,
                "coolCelsius": 24.5
            }
        }))?;

        let sample = require_sample(&parsed, jiff::Timestamp::now())?;

        assert_eq!(sample.device_name, "Nest (Living Room)");
        assert_eq!(sample.mode.as_deref(), Some("HEATCOOL"));
        assert_eq!(sample.heat_celsius, Some(18.0));
        assert_eq!(sample.cool_celsius, Some(24.5));
        Ok(())
    }

    #[test]
    fn missing_hvac_is_skipped_even_when_mode_is_heat() -> Result<(), String> {
        let parsed = device(serde_json::json!({
            "sdm.devices.traits.Info": { "customName": "Living Room Nest" },
            "sdm.devices.traits.ThermostatMode": { "mode": "HEAT" },
            "sdm.devices.traits.ThermostatTemperatureSetpoint": { "heatCelsius": 20.0 },
            "sdm.devices.traits.Temperature": { "ambientTemperatureCelsius": 19.0 }
        }))?;

        assert!(HeatingSample::from_thermostat(&parsed, jiff::Timestamp::now()).is_none());
        Ok(())
    }

    #[test]
    fn listed_thermostat_modes_are_stored_as_sent() -> Result<(), String> {
        for mode in ["HEAT", "COOL", "HEATCOOL", "HEAT_COOL", "OFF"] {
            let parsed = device(serde_json::json!({
                "sdm.devices.traits.ThermostatHvac": { "status": "OFF" },
                "sdm.devices.traits.ThermostatMode": { "mode": mode },
                "sdm.devices.traits.ThermostatEco": {
                    "mode": "OFF",
                    "heatCelsius": 10.0,
                    "coolCelsius": 28.0
                }
            }))?;
            let sample = require_sample(&parsed, jiff::Timestamp::now())?;
            assert_eq!(sample.mode.as_deref(), Some(mode));
            assert_eq!(sample.heat_celsius, None);
            assert_eq!(sample.cool_celsius, None);
        }
        Ok(())
    }

    #[test]
    fn manual_eco_replaces_the_standard_mode_and_setpoints() -> Result<(), String> {
        let parsed = device(serde_json::json!({
            "sdm.devices.traits.ThermostatHvac": { "status": "OFF" },
            "sdm.devices.traits.ThermostatMode": { "mode": "HEAT" },
            "sdm.devices.traits.ThermostatEco": {
                "mode": "MANUAL_ECO",
                "heatCelsius": 10.0,
                "coolCelsius": 28.0
            },
            "sdm.devices.traits.ThermostatTemperatureSetpoint": { "heatCelsius": 21.0 }
        }))?;

        let sample = require_sample(&parsed, jiff::Timestamp::now())?;

        assert_eq!(sample.mode.as_deref(), Some("MANUAL_ECO"));
        assert_eq!(sample.heat_celsius, Some(10.0));
        assert_eq!(sample.cool_celsius, Some(28.0));
        Ok(())
    }

    #[test]
    fn eco_mode_is_stored_as_sent() -> Result<(), String> {
        let parsed = device(serde_json::json!({
            "sdm.devices.traits.ThermostatHvac": { "status": "OFF" },
            "sdm.devices.traits.ThermostatMode": { "mode": "HEATCOOL" },
            "sdm.devices.traits.ThermostatEco": {
                "mode": "ECO",
                "heatCelsius": 12.0,
                "coolCelsius": 26.0
            }
        }))?;

        let sample = require_sample(&parsed, jiff::Timestamp::now())?;

        assert_eq!(sample.mode.as_deref(), Some("ECO"));
        assert_eq!(sample.heat_celsius, Some(12.0));
        assert_eq!(sample.cool_celsius, Some(26.0));
        Ok(())
    }

    #[test]
    fn blank_hvac_status_is_not_invented_as_off() -> Result<(), String> {
        let missing = device(serde_json::json!({
            "sdm.devices.traits.ThermostatHvac": {}
        }))?;
        let blank = device(serde_json::json!({
            "sdm.devices.traits.ThermostatHvac": { "status": "  " }
        }))?;

        assert!(HeatingSample::from_thermostat(&missing, jiff::Timestamp::now()).is_none());
        assert!(HeatingSample::from_thermostat(&blank, jiff::Timestamp::now()).is_none());
        Ok(())
    }

    #[test]
    fn hue_changed_parses_rfc3339() -> Result<(), String> {
        let report: TemperatureReport =
            serde_json::from_str(r#"{"changed":"2026-10-24T17:00:00.123Z","temperature":21.5}"#)
                .map_err(|error| error.to_string())?;

        assert_eq!(
            report.changed,
            "2026-10-24T17:00:00.123Z"
                .parse::<jiff::Timestamp>()
                .map_err(|error| error.to_string())?
        );
        assert_eq!(report.temperature, 21.5);
        Ok(())
    }

    #[test]
    fn timestamp_round_trips_as_bson_milliseconds() -> Result<(), String> {
        let timestamp = "2026-10-24T17:00:00.123456789Z"
            .parse::<jiff::Timestamp>()
            .map_err(|error| error.to_string())?;
        let sample = HeatingSample {
            device_name: "Nest".to_string(),
            timestamp,
            hvac_status: "OFF".to_string(),
            mode: None,
            heat_celsius: None,
            cool_celsius: None,
        };

        let bytes = bson::serialize_to_vec(&sample).map_err(|error| error.to_string())?;
        let document: bson::Document =
            bson::deserialize_from_slice(&bytes).map_err(|error| error.to_string())?;
        let stored = document
            .get_datetime("timestamp")
            .map_err(|error| error.to_string())?;
        assert_eq!(stored.timestamp_millis(), timestamp.as_millisecond());

        let restored: HeatingSample =
            bson::deserialize_from_slice(&bytes).map_err(|error| error.to_string())?;
        let truncated = jiff::Timestamp::from_millisecond(timestamp.as_millisecond())
            .map_err(|error| error.to_string())?;
        assert_eq!(restored.timestamp, truncated);
        assert_eq!(restored.timestamp.subsec_nanosecond(), 123_000_000);
        Ok(())
    }
}
