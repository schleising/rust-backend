use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use jiff::Timestamp;
use ureq::tls::TlsConfig;

use signal_hook::flag::register;

use super::errors::SensorError;
use super::models::{DeviceList, HueBridge, HueTemperatureList, TemperatureData};

use crate::database::errors::DatabaseError;

use crate::datastore::storage::Storage;

#[derive(Debug)]
pub struct Sensor {
    id: String,
    name: String,
}

pub struct Sensors<T> {
    bridge_ip_address: String,
    hue_application_key: String,
    sensors: Vec<Sensor>,
    data_store: T,
    /// Latest timestamp stored for each device. Seeded from Mongo once.
    remembered_timestamps: HashMap<String, Timestamp>,
    timestamps_seeded: bool,
}

/// Hue temperatures move slowly. The page reads stored rows on its own timer.
const HUE_POLL_INTERVAL: Duration = Duration::from_secs(30);

const HUE_DOMAIN: &str = "hue-bridge.home.arpa";
pub const HUE_DISCOVERY_URL: &str = "https://discovery.meethue.com/";
pub const HUE_APPLICATION_KEY_HEADER: &str = "hue-application-key";
pub const HUE_DEVICE_URL: &str = "/clip/v2/resource/device";
pub const HUE_TEMPERATURE_URL: &str = "/clip/v2/resource/temperature";

impl<T> Sensors<T>
where
    T: Storage<TemperatureData, Error = DatabaseError> + Send + 'static,
{
    pub fn new(hue_application_key: &str, data_store: T) -> Result<Self, SensorError> {
        log::trace!("Creating new Sensors");

        // Get the IP address of the Hue bridge
        let bridge_ip_address = Sensors::<T>::get_bridge()?;
        log::debug!("Bridge IP: {bridge_ip_address}");

        // Get the sensors from the Hue bridge
        let sensor_list = Sensors::<T>::get_sensors(&bridge_ip_address, hue_application_key)?;
        log::trace!("Sensors: {sensor_list:?}");

        // Create a new Sensors struct
        let sensors = Sensors {
            bridge_ip_address,
            hue_application_key: hue_application_key.to_string(),
            sensors: sensor_list,
            data_store,
            remembered_timestamps: HashMap::new(),
            timestamps_seeded: false,
        };

        // Return the Sensors struct
        Ok(sensors)
    }

    pub fn run(mut self) -> Result<thread::JoinHandle<()>, SensorError> {
        // Register signal handlers for SIGTERM and SIGINT
        let term = Arc::new(AtomicBool::new(false));
        register(signal_hook::consts::SIGTERM, Arc::clone(&term))?;
        register(signal_hook::consts::SIGINT, Arc::clone(&term))?;

        // Spawn a new thread to get the temperature
        Ok(thread::spawn(move || {
            while !term.load(Ordering::Relaxed) {
                match self.get_temperatures() {
                    Ok(temperatures) => {
                        log::trace!("Temperatures: {temperatures:?}");
                        if let Err(error) = self.store_new_temperatures(temperatures) {
                            log::error!("Error saving temperatures: {error}");
                        }
                    }
                    Err(error) => {
                        log::error!("Error getting temperatures: {error}");
                    }
                }

                thread::sleep(HUE_POLL_INTERVAL);
            }
        }))
    }

    fn get_bridge() -> Result<String, SensorError> {
        log::info!("Getting bridge");

        // Try getting the config from hue-bridge
        let response = ureq::get(format!("http://{HUE_DOMAIN}/api/0/config")).call()?;

        if response.status() == 200 {
            log::info!("Got response from hue-bridge");
            return Ok(HUE_DOMAIN.to_string());
        }

        log::info!("No response from hue-bridge, trying discovery");

        // Make a GET request to the Hue discovery URL
        let mut response = ureq::get(HUE_DISCOVERY_URL).call()?;

        log::trace!("Got response");

        // Parse the response body into a Vec<HueBridge>
        let body = response.body_mut().read_json::<Vec<HueBridge>>()?;

        log::trace!("Parsed body");

        let Some(bridge) = body.first() else {
            log::error!("Hue discovery returned no bridges");
            return Err(SensorError::NoBridge);
        };

        Ok(bridge.internalipaddress.clone())
    }

    fn get_sensors(
        bridge_ip_address: &str,
        hue_application_key: &str,
    ) -> Result<Vec<Sensor>, SensorError> {
        log::debug!("Getting sensors");
        let hue_device_url = format!("https://{bridge_ip_address}{HUE_DEVICE_URL}");
        log::debug!("Hue Device URL: {hue_device_url}");

        // Make a GET request to the Hue device URL
        let mut response = ureq::get(&hue_device_url)
            .header(HUE_APPLICATION_KEY_HEADER, hue_application_key)
            .config()
            .tls_config(TlsConfig::builder().disable_verification(true).build())
            .build()
            .call()?;
        log::trace!("Got response");

        // Parse the response body into a Device struct
        let body = response.body_mut().read_json::<DeviceList>()?;

        log::trace!("Parsed body");

        // Create a vector of Sensor structs filtering out sensors that are not temperature sensors (services[n].rtype == "temperature")
        let sensors: Vec<Sensor> = body
            .data
            .iter()
            .filter(|device| {
                device
                    .services
                    .iter()
                    .any(|service| service.rtype == "temperature")
            })
            .map(|device| Sensor {
                id: device
                    .services
                    .iter()
                    .find(|service| service.rtype == "temperature")
                    .map(|service| service.rid.clone())
                    .unwrap_or_else(|| {
                        log::warn!(
                            "No temperature service found for device: {}",
                            device.metadata.name
                        );
                        String::new()
                    }),
                name: device.metadata.name.clone(),
            })
            .collect();

        let name_column_width = sensors
            .iter()
            .map(|sensor| sensor.name.len())
            .max()
            .unwrap_or(0)
            .max("Name".len());

        // Log the sensors
        log::info!("Sensors:");
        log::info!(
            "{}{:width$} - {:36}",
            "Name",
            "",
            "Sensor ID",
            width = name_column_width - "Name".len()
        );
        for sensor in &sensors {
            log::info!(
                "{:width$} - {}",
                sensor.name,
                sensor.id,
                width = name_column_width
            );
        }

        // Log the number of sensors
        log::info!("Number of sensors: {}", sensors.len());

        log::trace!("Sensors: {sensors:?}");

        // Return the vector of Sensor structs
        Ok(sensors)
    }

    /// Write readings newer than the in-memory timestamp. Mongo is read once, to seed that map.
    fn store_new_temperatures(
        &mut self,
        temperatures: Vec<TemperatureData>,
    ) -> Result<(), DatabaseError> {
        if !self.timestamps_seeded {
            let latest = self
                .data_store
                .get_latest_items("device_name", "timestamp")?;
            self.remembered_timestamps = latest
                .into_iter()
                .map(|item| (item.device_name, item.timestamp))
                .collect();
            self.timestamps_seeded = true;
        }

        let fresh: Vec<TemperatureData> = temperatures
            .into_iter()
            .filter(|temp| match self.remembered_timestamps.get(&temp.device_name) {
                Some(stored) => *stored < temp.timestamp,
                None => true,
            })
            .collect();

        if fresh.is_empty() {
            log::debug!("No new temperatures to store");
            return Ok(());
        }

        self.data_store.save_items(&fresh)?;
        log::debug!("Stored {} new temperature record(s)", fresh.len());
        for temp in fresh {
            self.remembered_timestamps
                .insert(temp.device_name, temp.timestamp);
        }
        Ok(())
    }

    fn get_temperatures(&self) -> Result<Vec<TemperatureData>, SensorError> {
        log::debug!("Getting temperatures");

        let hue_temperature_url =
            format!("https://{}{}", self.bridge_ip_address, HUE_TEMPERATURE_URL);

        log::debug!("Hue Temperature URL: {hue_temperature_url}");

        // Request the temperature data for all sensors
        let mut response = ureq::get(hue_temperature_url)
            .header(HUE_APPLICATION_KEY_HEADER, &self.hue_application_key)
            .config()
            .tls_config(TlsConfig::builder().disable_verification(true).build())
            .build()
            .call()?;
        log::trace!("Got response");

        // Parse the response body into a Temperatures struct
        let body = response.body_mut().read_json::<HueTemperatureList>()?;

        log::trace!("Parsed body");

        // Create a vector of Temperature structs
        let temperatures: Vec<TemperatureData> = body
            .data
            .iter()
            .map(|temperature| TemperatureData {
                device_name: self
                    .sensors
                    .iter()
                    .find(|sensor| sensor.id == temperature.id)
                    .map(|sensor| sensor.name.clone())
                    .unwrap_or_else(|| {
                        log::warn!("Sensor not found for temperature data: {}", temperature.id);
                        "Unknown".to_string()
                    }),
                online: true,
                timestamp: temperature.temperature.temperature_report.changed,
                temperature: temperature.temperature.temperature_report.temperature,
                humidity: 0.0,
            })
            .collect();

        // Return the vector of Temperature structs
        Ok(temperatures)
    }
}
