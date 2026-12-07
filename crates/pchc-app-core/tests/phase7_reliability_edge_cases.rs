//! Phase 7 QA, Mandatory Edge Cases (Section 29), Reliability, WAL Crash Recovery,
//! and Offline CSP Verification Suite.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use async_trait::async_trait;
use chrono::Utc;
use pchc_app_core::{AppFacade, AppResult};
use pchc_core::{
    AdditionalHardwareItem, AudioMicSampleResult, AudioTestMode, BatterySummary, BiosInfo,
    ConfidenceLevel, CpuSummary, CreateSessionRequest, DataSource,
    DisplaySummary, DriverHealthSummary, FirmwareMode, FirmwareSecurityReport,
    GenerateReportRequest, GpuKind, GpuSummary, InspectionCategory, InspectionProfile,
    MemorySummary, MotherboardInfo, OsHealthReport, PhysicalConditionSeverity,
    PhysicalInspectionEntry, PlatformEnvironment, PnPProblemDevice, ReportFormat,
    SecurityFirmwareSummary, SessionStatus, Severity, SmartAccessStatus, StorageSmartSnapshot,
    StorageSummary, SystemIdentity, SystemInventory, TestStatus,
};
use pchc_hal::{
    BatteryLiveSnapshot, BatteryReportHistoryEntry, BluetoothRadioReport, CameraDeviceDescriptor,
    CpuTelemetrySnapshot, DetailedDisplayInfo, GpuTelemetrySnapshot, HalError,
    HardwareDiscoveryHal, InputHardwareCapabilities, InteractivePeripheralHal,
    LocalNetworkPingResult, MountedVolumeInfo, NetworkEnvironmentSnapshot, PlatformTelemetryHal,
    SystemAuditHal, UsbPortTopologyEntry,
};
use pchc_storage::SqliteStore;
use uuid::Uuid;

#[derive(Clone, Default)]
struct EdgeScenario {
    no_dgpu: bool,
    no_battery: bool,
    multi_gpu: bool,
    multi_ssd_with_critical_fail: bool,
    unknown_hardware: bool,
    broken_drivers: bool,
    inaccessible_sensors: bool,
    blocked_smart: bool,
    limited_permissions: bool,
}

struct EdgeMockHal {
    scenario: EdgeScenario,
    unplug_usb_on_verify: AtomicBool,
    display_res_step: AtomicUsize,
}

impl EdgeMockHal {
    fn new(scenario: EdgeScenario) -> Self {
        Self {
            scenario,
            unplug_usb_on_verify: AtomicBool::new(false),
            display_res_step: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl HardwareDiscoveryHal for EdgeMockHal {
    fn backend_name(&self) -> &'static str {
        "Phase7EdgeMockHal"
    }

    fn is_bootable_environment(&self) -> bool {
        false
    }

    async fn discover_system(&self) -> Result<SystemInventory, HalError> {
        let mut gpus = Vec::new();
        if self.scenario.no_dgpu {
            gpus.push(GpuSummary {
                name: "Intel UHD Graphics".into(),
                vendor: "Intel".into(),
                kind: GpuKind::Integrated,
                vendor_id: Some(0x8086),
                device_id: Some(0x9A49),
                dedicated_vram_mb: Some(128),
                shared_memory_mb: Some(8192),
                driver_version: Some("31.0.101.5186".into()),
                driver_date: None,
                pnp_device_id: Some("PCI\\VEN_8086".into()),
            });
        } else if self.scenario.multi_gpu {
            gpus.push(GpuSummary {
                name: "AMD Radeon 780M".into(),
                vendor: "AMD".into(),
                kind: GpuKind::Integrated,
                vendor_id: Some(0x1002),
                device_id: Some(0x15BF),
                dedicated_vram_mb: Some(512),
                shared_memory_mb: Some(8192),
                driver_version: Some("24.3.1".into()),
                driver_date: None,
                pnp_device_id: None,
            });
            gpus.push(GpuSummary {
                name: "NVIDIA GeForce RTX 4060 Laptop GPU".into(),
                vendor: "NVIDIA".into(),
                kind: GpuKind::Discrete,
                vendor_id: Some(0x10DE),
                device_id: Some(0x28A0),
                dedicated_vram_mb: Some(8192),
                shared_memory_mb: Some(8192),
                driver_version: Some("551.86".into()),
                driver_date: None,
                pnp_device_id: None,
            });
        }

        let mut storage = vec![StorageSummary {
            device_index: Some(0),
            model: if self.scenario.unknown_hardware {
                "Unknown NVMe Disk".into()
            } else {
                "Samsung PM9A1 512GB".into()
            },
            serial_number: None,
            firmware_revision: None,
            capacity_bytes: Some(512_000_000_000),
            interface_type: Some("NVMe".into()),
            media_type: Some("SSD".into()),
            is_removable: false,
            pnp_device_id: None,
        }];
        if self.scenario.multi_ssd_with_critical_fail {
            storage.push(StorageSummary {
                device_index: Some(1),
                model: "Secondary SATA SSD 1TB".into(),
                serial_number: None,
                firmware_revision: None,
                capacity_bytes: Some(1_000_000_000_000),
                interface_type: Some("SATA".into()),
                media_type: Some("SSD".into()),
                is_removable: false,
                pnp_device_id: None,
            });
        }

        let drivers = if self.scenario.broken_drivers {
            DriverHealthSummary {
                total_pnp_devices: 120,
                problem_devices: vec![
                    PnPProblemDevice {
                        name: "PCI Simple Communications Controller".into(),
                        pnp_device_id: "PCI\\VEN_8086&DEV_51E0".into(),
                        class_name: Some("System".into()),
                        problem_code: 28,
                    },
                    PnPProblemDevice {
                        name: "Realtek Audio".into(),
                        pnp_device_id: "HDAUDIO\\FUNC_01".into(),
                        class_name: Some("MEDIA".into()),
                        problem_code: 43,
                    },
                ],
                unknown_devices_count: 2,
            }
        } else {
            DriverHealthSummary {
                total_pnp_devices: 115,
                problem_devices: vec![],
                unknown_devices_count: 0,
            }
        };

        Ok(SystemInventory {
            captured_at: Utc::now(),
            platform: PlatformEnvironment {
                os_name: "Windows".into(),
                os_version: "11".into(),
                os_build: Some("26100".into()),
                architecture: "x86_64".into(),
                hostname: Some("QA-WORKSTATION".into()),
                is_elevated: !self.scenario.limited_permissions,
                os_activation_status: Some("Licensed".into()),
            },
            system: SystemIdentity {
                manufacturer: if self.scenario.unknown_hardware {
                    Some("To be filled by O.E.M.".into())
                } else {
                    Some("Dell Inc.".into())
                },
                model: if self.scenario.unknown_hardware {
                    None
                } else {
                    Some("Precision 5680".into())
                },
                serial_number: Some("SN-QA-12345".into()),
                sku: None,
                uuid: None,
                chassis_type: Some(if self.scenario.no_battery {
                    "Desktop".into()
                } else {
                    "Notebook".into()
                }),
                sources: vec![DataSource::Smbios],
            },
            motherboard: MotherboardInfo {
                manufacturer: if self.scenario.unknown_hardware {
                    None
                } else {
                    Some("Dell Inc.".into())
                },
                product: Some("0ABCDE".into()),
                version: None,
                serial_number: None,
            },
            bios: BiosInfo {
                vendor: Some("Dell Inc.".into()),
                version: Some("1.9.0".into()),
                release_date: None,
                firmware_mode: FirmwareMode::Uefi,
            },
            cpu: CpuSummary {
                vendor: Some("GenuineIntel".into()),
                brand: Some("Intel Core i7-13700H".into()),
                family: None,
                model: None,
                stepping: None,
                physical_cores: Some(14),
                logical_threads: Some(20),
                base_clock_mhz: Some(2400),
                max_clock_mhz: Some(5000),
                l1_cache_kb: None,
                l2_cache_kb: None,
                l3_cache_kb: None,
                virtualization_supported: Some(true),
                virtualization_enabled_in_firmware: Some(true),
                isa_features: vec!["AVX2".into()],
            },
            gpus,
            memory: MemorySummary {
                total_physical_mb: Some(32768),
                smbios_max_capacity_mb: Some(65536),
                total_slots: Some(2),
                populated_slots: 2,
                channel_mode_hint: Some("Dual Channel".into()),
                ecc_supported: Some(false),
                modules: vec![],
            },
            storage,
            displays: vec![DisplaySummary {
                name: "Primary Panel".into(),
                adapter_name: None,
                width_px: Some(1920),
                height_px: Some(1080),
                refresh_rate_hz: Some(60),
                bits_per_color: Some(8),
                is_primary: true,
                is_internal_guess: Some(!self.scenario.no_battery),
            }],
            battery: BatterySummary {
                present: !self.scenario.no_battery,
                count: if self.scenario.no_battery { 0 } else { 1 },
                ac_online: Some(true),
                charge_percent: if self.scenario.no_battery { None } else { Some(88) },
                charging_state: if self.scenario.no_battery {
                    None
                } else {
                    Some("AC".into())
                },
                name: None,
                manufacturer: None,
                chemistry: None,
                serial_number: None,
                design_capacity_mwh: if self.scenario.no_battery {
                    None
                } else {
                    Some(86000)
                },
                full_charge_capacity_mwh: if self.scenario.no_battery {
                    None
                } else {
                    Some(78000)
                },
                cycle_count: if self.scenario.no_battery { None } else { Some(45) },
                health_percent: if self.scenario.no_battery {
                    None
                } else {
                    Some(90.7)
                },
            },
            network_adapters: vec![],
            usb_controllers: vec![],
            audio_devices: vec![],
            webcams: vec![],
            sensors_and_extras: vec![],
            drivers,
            security_firmware: SecurityFirmwareSummary {
                tpm_present: Some(true),
                tpm_enabled: Some(true),
                tpm_spec_version: Some("2.0".into()),
                secure_boot_enabled: Some(true),
                bitlocker_status: None,
                defender_enabled: Some(true),
                notes: vec![],
            },
            discovery_warnings: vec![],
        })
    }
}

#[async_trait]
impl PlatformTelemetryHal for EdgeMockHal {
    async fn sample_cpu_telemetry(&self) -> Result<CpuTelemetrySnapshot, HalError> {
        Ok(CpuTelemetrySnapshot {
            total_usage_pct: if self.scenario.inaccessible_sensors {
                None
            } else {
                Some(22.0)
            },
            per_core_usage_pct: vec![],
            current_clock_mhz: if self.scenario.inaccessible_sensors {
                None
            } else {
                Some(3400.0)
            },
            max_clock_mhz: Some(5000.0),
            perf_limit_pct: if self.scenario.inaccessible_sensors {
                None
            } else {
                Some(100.0)
            },
            acpi_temp_celsius: if self.scenario.inaccessible_sensors {
                None
            } else {
                Some(56.0)
            },
            package_power_watts: None,
            note: if self.scenario.inaccessible_sensors {
                Some("Thermal ACPI zone unavailable in VM/guest".into())
            } else {
                None
            },
        })
    }

    async fn sample_gpu_telemetry(&self) -> Result<Vec<GpuTelemetrySnapshot>, HalError> {
        if self.scenario.no_dgpu {
            return Ok(vec![GpuTelemetrySnapshot {
                adapter_index: 0,
                name: "Intel UHD Graphics".into(),
                vendor: "Intel".into(),
                driver_version: Some("31.0.101.5186".into()),
                vram_total_mb: Some(128),
                vram_used_mb: Some(40),
                temp_celsius: if self.scenario.inaccessible_sensors {
                    None
                } else {
                    Some(49.0)
                },
                hotspot_temp_celsius: None,
                memory_temp_celsius: None,
                core_clock_mhz: Some(1100),
                memory_clock_mhz: None,
                power_watts: None,
                utilization_pct: Some(5.0),
                fan_speed_pct: None,
                fan_rpm: None,
                pcie_gen: None,
                pcie_width: None,
                throttling_reasons: vec![],
                tdr_events_recent: 0,
                source: "DXGI".into(),
            }]);
        }
        if self.scenario.multi_gpu {
            return Ok(vec![
                GpuTelemetrySnapshot {
                    adapter_index: 0,
                    name: "AMD Radeon 780M".into(),
                    vendor: "AMD".into(),
                    driver_version: Some("24.3.1".into()),
                    vram_total_mb: Some(512),
                    vram_used_mb: Some(120),
                    temp_celsius: Some(48.0),
                    hotspot_temp_celsius: None,
                    memory_temp_celsius: None,
                    core_clock_mhz: Some(1800),
                    memory_clock_mhz: None,
                    power_watts: None,
                    utilization_pct: Some(4.0),
                    fan_speed_pct: None,
                    fan_rpm: None,
                    pcie_gen: None,
                    pcie_width: None,
                    throttling_reasons: vec![],
                    tdr_events_recent: 0,
                    source: "DXGI".into(),
                },
                GpuTelemetrySnapshot {
                    adapter_index: 1,
                    name: "NVIDIA GeForce RTX 4060 Laptop GPU".into(),
                    vendor: "NVIDIA".into(),
                    driver_version: Some("551.86".into()),
                    vram_total_mb: Some(8192),
                    vram_used_mb: Some(512),
                    temp_celsius: Some(58.0),
                    hotspot_temp_celsius: Some(67.0),
                    memory_temp_celsius: Some(62.0),
                    core_clock_mhz: Some(2200),
                    memory_clock_mhz: Some(8000),
                    power_watts: Some(45.0),
                    utilization_pct: Some(15.0),
                    fan_speed_pct: Some(35),
                    fan_rpm: Some(2100),
                    pcie_gen: Some(4),
                    pcie_width: Some(8),
                    throttling_reasons: vec![],
                    tdr_events_recent: 0,
                    source: "NVML".into(),
                },
            ]);
        }
        Ok(vec![])
    }

    async fn read_storage_smart(&self) -> Result<Vec<StorageSmartSnapshot>, HalError> {
        if self.scenario.blocked_smart {
            return Err(HalError::PermissionDenied(
                "SMART IOCTL requires elevated probe or unblocked USB/RAID controller".into(),
            ));
        }
        let mut out = vec![StorageSmartSnapshot {
            device_index: 0,
            model: "Primary NVMe SSD".into(),
            serial_number: Some("SSD-0001".into()),
            firmware_revision: None,
            interface_type: Some("NVMe".into()),
            capacity_bytes: Some(512_000_000_000),
            smart_status: SmartAccessStatus::Accessible,
            power_on_hours: Some(300),
            power_cycle_count: Some(25),
            host_reads_gb: Some(1200),
            host_writes_gb: Some(900),
            reallocated_sectors: None,
            pending_sectors: None,
            uncorrectable_errors: None,
            nvme_percentage_used: Some(2),
            nvme_available_spare_pct: Some(100),
            temperature_celsius: Some(37),
            media_errors: Some(0),
            unsafe_shutdowns: Some(2),
            notes: vec![],
        }];
        if self.scenario.multi_ssd_with_critical_fail {
            out.push(StorageSmartSnapshot {
                device_index: 1,
                model: "Failing SATA SSD".into(),
                serial_number: Some("SSD-FAIL-02".into()),
                firmware_revision: None,
                interface_type: Some("SATA".into()),
                capacity_bytes: Some(1_000_000_000_000),
                smart_status: SmartAccessStatus::Accessible,
                power_on_hours: Some(18500),
                power_cycle_count: Some(1200),
                host_reads_gb: None,
                host_writes_gb: None,
                reallocated_sectors: Some(140),
                pending_sectors: Some(16),
                uncorrectable_errors: Some(9),
                nvme_percentage_used: None,
                nvme_available_spare_pct: None,
                temperature_celsius: Some(46),
                media_errors: Some(9),
                unsafe_shutdowns: Some(15),
                notes: vec!["Critical SMART wear & pending sector errors".into()],
            });
        }
        Ok(out)
    }

    async fn read_battery_live(&self) -> Result<BatteryLiveSnapshot, HalError> {
        if self.scenario.no_battery {
            return Ok(BatteryLiveSnapshot {
                present: false,
                count: 0,
                name: None,
                manufacturer: None,
                chemistry: None,
                serial_number: None,
                ac_online: Some(true),
                charging: None,
                discharging: None,
                critical: None,
                voltage_mv: None,
                rate_mw: None,
                current_capacity_mwh: None,
                design_capacity_mwh: None,
                full_charge_capacity_mwh: None,
                cycle_count: None,
                temperature_celsius: None,
                estimated_runtime_mins: None,
                notes: vec!["Desktop / no battery present".into()],
            });
        }
        if self.scenario.limited_permissions {
            return Err(HalError::PermissionDenied(
                "Battery IOCTL access blocked by policy".into(),
            ));
        }
        Ok(BatteryLiveSnapshot {
            present: true,
            count: 1,
            name: Some("DELL 86Wh".into()),
            manufacturer: Some("SMP".into()),
            chemistry: Some("LiP".into()),
            serial_number: Some("BAT-991".into()),
            ac_online: Some(true),
            charging: Some(false),
            discharging: Some(false),
            critical: Some(false),
            voltage_mv: Some(11400),
            rate_mw: Some(0),
            current_capacity_mwh: Some(72000),
            design_capacity_mwh: Some(86000),
            full_charge_capacity_mwh: Some(78000),
            cycle_count: Some(45),
            temperature_celsius: if self.scenario.inaccessible_sensors {
                None
            } else {
                Some(31.0)
            },
            estimated_runtime_mins: None,
            notes: vec![],
        })
    }

    async fn run_battery_report_history(&self) -> Result<Vec<BatteryReportHistoryEntry>, HalError> {
        Ok(vec![])
    }

    async fn run_elevated_storage_smart(&self) -> Result<Vec<StorageSmartSnapshot>, HalError> {
        self.read_storage_smart().await
    }
}

#[async_trait]
impl InteractivePeripheralHal for EdgeMockHal {
    async fn inspect_displays_detailed(&self) -> Result<Vec<DetailedDisplayInfo>, HalError> {
        let step = self.display_res_step.fetch_add(1, Ordering::SeqCst);
        if step == 0 {
            Ok(vec![DetailedDisplayInfo {
                name: "\\\\.\\DISPLAY1".into(),
                adapter_name: Some("Primary".into()),
                connection_tech: "eDP".into(),
                width_px: Some(1920),
                height_px: Some(1080),
                refresh_rate_hz: Some(60),
                bits_per_color: Some(8),
                hdr_supported: Some(false),
                hdr_enabled: Some(false),
                brightness_percent: Some(80),
                is_primary: true,
            }])
        } else {
            // Simulate mid-test display resolution / hotplug change
            Ok(vec![
                DetailedDisplayInfo {
                    name: "\\\\.\\DISPLAY1".into(),
                    adapter_name: Some("Primary".into()),
                    connection_tech: "eDP".into(),
                    width_px: Some(2560),
                    height_px: Some(1600),
                    refresh_rate_hz: Some(165),
                    bits_per_color: Some(10),
                    hdr_supported: Some(true),
                    hdr_enabled: Some(true),
                    brightness_percent: Some(80),
                    is_primary: true,
                },
                DetailedDisplayInfo {
                    name: "\\\\.\\DISPLAY2".into(),
                    adapter_name: Some("External HDMI".into()),
                    connection_tech: "HDMI".into(),
                    width_px: Some(3840),
                    height_px: Some(2160),
                    refresh_rate_hz: Some(60),
                    bits_per_color: Some(8),
                    hdr_supported: Some(false),
                    hdr_enabled: Some(false),
                    brightness_percent: None,
                    is_primary: false,
                },
            ])
        }
    }

    async fn inspect_input_capabilities(&self) -> Result<InputHardwareCapabilities, HalError> {
        Ok(InputHardwareCapabilities {
            keyboard_count: 1,
            mouse_count: 1,
            precision_touchpad_detected: !self.scenario.no_battery,
            hid_touchpad_names: vec![],
        })
    }

    async fn enumerate_cameras(&self) -> Result<Vec<CameraDeviceDescriptor>, HalError> {
        if self.scenario.limited_permissions {
            return Err(HalError::PermissionDenied(
                "Windows Camera privacy setting disabled".into(),
            ));
        }
        Ok(vec![CameraDeviceDescriptor {
            index: 0,
            friendly_name: "Integrated Webcam".into(),
            symbolic_link: None,
        }])
    }

    async fn play_audio_test_signal(&self, _mode: AudioTestMode) -> Result<String, HalError> {
        Ok("Tone played".into())
    }

    async fn record_and_analyze_mic(&self, duration_ms: u64) -> Result<AudioMicSampleResult, HalError> {
        if self.scenario.limited_permissions {
            return Err(HalError::PermissionDenied(
                "Microphone access blocked by Windows privacy settings".into(),
            ));
        }
        Ok(AudioMicSampleResult {
            duration_ms,
            sample_rate_hz: 48000,
            channels: 1,
            rms_level: 0.08,
            peak_level: 0.25,
            clipping_detected: false,
            playback_ready: true,
        })
    }

    async fn replay_last_mic_sample(&self) -> Result<(), HalError> {
        Ok(())
    }

    async fn list_mounted_volumes(&self) -> Result<Vec<MountedVolumeInfo>, HalError> {
        Ok(vec![MountedVolumeInfo {
            root_path: "F:\\".into(),
            label: Some("QA_USB".into()),
            drive_type: "Removable".into(),
            file_system: Some("exFAT".into()),
            total_bytes: Some(32_000_000_000),
            free_bytes: Some(16_000_000_000),
        }])
    }

    async fn verify_removable_volume(&self, root_path: &str) -> Result<String, HalError> {
        if self.unplug_usb_on_verify.load(Ordering::SeqCst) {
            return Err(HalError::QueryFailed(format!(
                "Removable volume '{root_path}' disconnected mid-test"
            )));
        }
        Ok(format!("Verified safe temp file on {root_path}"))
    }

    async fn list_usb_ports(&self) -> Result<Vec<UsbPortTopologyEntry>, HalError> {
        Ok(vec![])
    }

    async fn inspect_network_and_bluetooth(&self) -> Result<NetworkEnvironmentSnapshot, HalError> {
        if self.scenario.limited_permissions {
            return Err(HalError::PermissionDenied(
                "Wi-Fi SSID enumeration blocked (Location permission required on Windows 11 24H2+)".into(),
            ));
        }
        Ok(NetworkEnvironmentSnapshot {
            wifi: vec![],
            ethernet: vec![],
            bluetooth: BluetoothRadioReport {
                radio_present: true,
                radio_name: Some("Intel Bluetooth".into()),
                radio_address: None,
                connectable: Some(true),
                discoverable: Some(false),
                devices: vec![],
                note: None,
            },
        })
    }

    async fn ping_local_gateway(&self, target_ip: &str) -> Result<LocalNetworkPingResult, HalError> {
        Ok(LocalNetworkPingResult {
            target_ip: target_ip.into(),
            packets_sent: 4,
            packets_received: 4,
            packet_loss_pct: 0.0,
            avg_rtt_ms: Some(1.2),
        })
    }

    async fn probe_internet_reachability(&self) -> Result<LocalNetworkPingResult, HalError> {
        Ok(LocalNetworkPingResult {
            target_ip: "1.1.1.1".into(),
            packets_sent: 4,
            packets_received: 0,
            packet_loss_pct: 100.0,
            avg_rtt_ms: None,
        })
    }
}

#[async_trait]
impl SystemAuditHal for EdgeMockHal {
    async fn inspect_firmware_and_security(
        &self,
        _inventory: Option<&SystemInventory>,
    ) -> Result<FirmwareSecurityReport, HalError> {
        Ok(FirmwareSecurityReport {
            firmware_mode: "Uefi".into(),
            bios_vendor: Some("Dell Inc.".into()),
            bios_version: Some("1.9.0".into()),
            secure_boot_enabled: Some(true),
            tpm_present: Some(true),
            tpm_enabled: Some(true),
            tpm_spec_version: Some("2.0".into()),
            virtualization_firmware_enabled: Some(true),
            driver_signature_enforced: Some(true),
            bitlocker_status: None,
            defender_realtime_enabled: Some(true),
            firewall_profiles_enabled: vec!["Domain".into(), "Private".into(), "Public".into()],
            windows_activation: Some("Licensed".into()),
            pnp_error_count: if self.scenario.broken_drivers { 2 } else { 0 },
            read_only_verified: true,
            notes: vec![],
        })
    }

    async fn inspect_windows_os_and_logs(
        &self,
        _inventory: Option<&SystemInventory>,
    ) -> Result<OsHealthReport, HalError> {
        Ok(OsHealthReport {
            os_name: "Windows 11".into(),
            os_version: "11".into(),
            os_build: Some("26100".into()),
            activation_status: Some("Licensed".into()),
            missing_or_problem_drivers: if self.scenario.broken_drivers {
                vec!["PCI Simple Communications (CM_PROB_28)".into()]
            } else {
                vec![]
            },
            unknown_devices_count: if self.scenario.broken_drivers { 2 } else { 0 },
            installed_hotfixes_count: Some(12),
            latest_hotfix_date: None,
            pending_reboot_for_update: Some(false),
            critical_events_30d: 0,
            unexpected_shutdowns_41_30d: 0,
            bsod_events_1001_30d: 0,
            minidump_files_count: 0,
            whea_hardware_errors_30d: 0,
            disk_fs_errors_30d: 0,
            system_drive_free_gb: Some(250.0),
            system_drive_total_gb: Some(500.0),
            startup_entries_count: 3,
            software_vs_hardware_summary: "Healthy".into(),
            notes: vec![],
        })
    }

    async fn inspect_additional_hardware(
        &self,
        _inventory: Option<&SystemInventory>,
    ) -> Result<Vec<AdditionalHardwareItem>, HalError> {
        Ok(vec![])
    }
}

fn temp_workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pchc_phase7_{name}_{}", Uuid::new_v4()));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn build_facade_in_mem(hal: Arc<EdgeMockHal>, dir: &Path) -> AppResult<AppFacade> {
    let store = SqliteStore::open_in_memory()?;
    AppFacade::initialize(
        hal.clone(),
        hal.clone(),
        hal.clone(),
        hal,
        store,
        dir.to_path_buf(),
        dir.join("logs"),
    )
}

#[tokio::test]
async fn edge_case_desktop_no_dgpu_and_no_battery_re_normalizes_weights() -> AppResult<()> {
    let dir = temp_workspace("no_dgpu_no_bat");
    let hal = Arc::new(EdgeMockHal::new(EdgeScenario {
        no_dgpu: true,
        no_battery: true,
        ..Default::default()
    }));
    let facade = build_facade_in_mem(hal, &dir)?;
    let detail = facade
        .start_new_session(CreateSessionRequest {
            profile: InspectionProfile::QuickCheck,
            shop_name: None,
            inspector_name: None,
            customer_name: None,
            advertised_spec: None,
        })
        .await?;

    let bat = facade
        .run_diagnostic_module(Some(&detail.session.id), "battery_diagnostics", false)
        .await?;
    assert_eq!(bat.status, TestStatus::NotAvailable);

    let gpu = facade
        .run_diagnostic_module(Some(&detail.session.id), "gpu_diagnostics", false)
        .await?;
    assert_eq!(gpu.status, TestStatus::Pass);

    let scores = facade.compute_session_scores(Some(&detail.session.id)).await?;
    assert!(scores.battery_health_score.is_none());
    assert!(scores.overall_health_score > 70.0);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn edge_case_multi_gpu_and_multi_ssd_critical_failure_non_masking() -> AppResult<()> {
    let dir = temp_workspace("multi_gpu_ssd");
    let hal = Arc::new(EdgeMockHal::new(EdgeScenario {
        multi_gpu: true,
        multi_ssd_with_critical_fail: true,
        ..Default::default()
    }));
    let facade = build_facade_in_mem(hal, &dir)?;
    let detail = facade
        .start_new_session(CreateSessionRequest {
            profile: InspectionProfile::StandardInspection,
            shop_name: None,
            inspector_name: None,
            customer_name: None,
            advertised_spec: None,
        })
        .await?;

    let gpu = facade
        .run_diagnostic_module(Some(&detail.session.id), "gpu_diagnostics", false)
        .await?;
    assert_eq!(gpu.status, TestStatus::Pass);

    let storage = facade
        .run_diagnostic_module(Some(&detail.session.id), "storage_diagnostics", false)
        .await?;
    assert_eq!(storage.status, TestStatus::Fail);
    assert!(matches!(storage.severity, Severity::Critical | Severity::High));

    // Even if CPU and thermal pass cleanly, failing 2nd SSD cannot be masked
    let _ = facade
        .run_diagnostic_module(Some(&detail.session.id), "cpu_diagnostics", false)
        .await?;
    let _ = facade
        .run_diagnostic_module(Some(&detail.session.id), "thermal_cooling_diagnostics", false)
        .await?;

    let scores = facade.compute_session_scores(Some(&detail.session.id)).await?;
    assert!(!scores.critical_issues.is_empty());
    assert!(scores.overall_health_score <= 49.0);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn edge_case_unknown_hardware_broken_drivers_and_inaccessible_sensors() -> AppResult<()> {
    let dir = temp_workspace("unknown_broken_sensors");
    let hal = Arc::new(EdgeMockHal::new(EdgeScenario {
        unknown_hardware: true,
        broken_drivers: true,
        inaccessible_sensors: true,
        ..Default::default()
    }));
    let facade = build_facade_in_mem(hal, &dir)?;
    let detail = facade
        .start_new_session(CreateSessionRequest {
            profile: InspectionProfile::QuickCheck,
            shop_name: None,
            inspector_name: None,
            customer_name: None,
            advertised_spec: None,
        })
        .await?;
    let inv = detail.inventory.as_ref();
    assert!(inv.is_some());
    if let Some(inv) = inv {
        assert_eq!(inv.drivers.problem_devices.len(), 2);
        assert_eq!(inv.drivers.unknown_devices_count, 2);
    }

    let thermal = facade
        .run_diagnostic_module(Some(&detail.session.id), "thermal_cooling_diagnostics", false)
        .await?;
    // Missing ACPI/GPU sensors must degrade cleanly (Warning / NotAvailable), never panic or report 0 C pass
    assert_ne!(thermal.status, TestStatus::Fail);

    let scores = facade.compute_session_scores(Some(&detail.session.id)).await?;
    assert!(scores.software_health_score < 100.0);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn edge_case_blocked_smart_and_limited_permissions() -> AppResult<()> {
    let dir = temp_workspace("blocked_perms");
    let hal = Arc::new(EdgeMockHal::new(EdgeScenario {
        blocked_smart: true,
        limited_permissions: true,
        ..Default::default()
    }));
    let facade = build_facade_in_mem(hal, &dir)?;
    let detail = facade
        .start_new_session(CreateSessionRequest {
            profile: InspectionProfile::QuickCheck,
            shop_name: None,
            inspector_name: None,
            customer_name: None,
            advertised_spec: None,
        })
        .await?;

    // Blocked SMART should return diagnostic limitation cleanly without crashing
    let st = facade
        .run_diagnostic_module(Some(&detail.session.id), "storage_diagnostics", false)
        .await;
    // Storage diagnostic handles HAL error or reports SMART blocked limitation
    assert!(st.is_ok() || matches!(st, Err(pchc_app_core::AppError::Diagnostic(_))));

    // Limited permissions on mic, camera, and Wi-Fi return PermissionDenied cleanly
    assert!(facade.enumerate_cameras().await.is_err());
    assert!(facade.record_and_analyze_mic(200).await.is_err());
    assert!(facade.inspect_network_and_bluetooth().await.is_err());

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn edge_case_mid_test_usb_unplug_and_display_resolution_change() -> AppResult<()> {
    let dir = temp_workspace("unplug_display");
    let hal = Arc::new(EdgeMockHal::new(EdgeScenario::default()));
    let facade = build_facade_in_mem(hal.clone(), &dir)?;

    let vols = facade.list_mounted_volumes().await?;
    assert_eq!(vols.len(), 1);
    assert!(facade.verify_removable_volume("F:\\").await.is_ok());

    // Simulate physical unplug mid-test
    hal.unplug_usb_on_verify.store(true, Ordering::SeqCst);
    assert!(facade.verify_removable_volume("F:\\").await.is_err());

    // Simulate display resolution + external monitor hotplug change mid-test
    let d1 = facade.inspect_displays_detailed().await?;
    assert_eq!(d1.len(), 1);
    assert_eq!(d1[0].width_px, Some(1920));

    let d2 = facade.inspect_displays_detailed().await?;
    assert_eq!(d2.len(), 2);
    assert_eq!(d2[0].width_px, Some(2560));
    assert_eq!(d2[1].connection_tech, "HDMI");

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn reliability_repeated_session_create_save_resume_and_report_cycles() -> AppResult<()> {
    let dir = temp_workspace("session_cycles");
    let db_path = dir.join("qa_cycles.sqlite");
    let hal = Arc::new(EdgeMockHal::new(EdgeScenario::default()));

    let store = SqliteStore::open(&db_path)?;
    let facade = AppFacade::initialize(
        hal.clone(),
        hal.clone(),
        hal.clone(),
        hal,
        store,
        dir.clone(),
        dir.join("logs"),
    )?;

    let mut session_ids = Vec::new();
    for cycle in 0..10 {
        let detail = facade
            .start_new_session(CreateSessionRequest {
                profile: InspectionProfile::QuickCheck,
                shop_name: Some("QA Bench".into()),
                inspector_name: Some(format!("Tech-{cycle}")),
                customer_name: None,
                advertised_spec: None,
            })
            .await?;

        let _ = facade
            .run_diagnostic_module(Some(&detail.session.id), "cpu_diagnostics", false)
            .await?;
        let _ = facade.save_physical_inspection_item(
            &detail.session.id,
            PhysicalInspectionEntry {
                item_key: "chassis_cracks".into(),
                label: "Chassis & Frame Cracks".into(),
                severity: PhysicalConditionSeverity::None,
                notes: format!("Cycle {cycle} OK"),
                evidence_ids: Vec::new(),
                updated_at: Utc::now(),
            },
        )?;
        let rep = facade
            .generate_session_report(
                &detail.session.id,
                GenerateReportRequest {
                    format: ReportFormat::Json,
                    redact_sensitive: true,
                    shop_name: Some("QA Bench".into()),
                    inspector_name: Some("QA".into()),
                    customer_name: None,
                    suggested_price: None,
                    summary_notes: None,
                    signature_text: None,
                    technical_recommendations: vec![],
                },
            )
            .await?;
        assert!(std::path::Path::new(&rep.file_path).exists());

        let _ = facade.update_session_progress(
            &detail.session.id,
            21,
            SessionStatus::Completed,
            Some("Cycle completed"),
        )?;
        session_ids.push(detail.session.id);
    }

    assert_eq!(facade.list_sessions()?.len(), 10);
    for sid in &session_ids {
        let reopened = facade.open_session(sid).await?;
        assert_eq!(reopened.session.status, SessionStatus::Completed);
        assert_eq!(facade.list_session_reports(sid)?.len(), 1);
    }

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn reliability_forced_crash_wal_recovery_marks_interrupted_and_preserves_data() -> AppResult<()> {
    let dir = temp_workspace("crash_wal");
    let db_path = dir.join("crash_wal.sqlite");
    let hal = Arc::new(EdgeMockHal::new(EdgeScenario::default()));

    let active_sid = {
        let store = SqliteStore::open(&db_path)?;
        let facade = AppFacade::initialize(
            hal.clone(),
            hal.clone(),
            hal.clone(),
            hal.clone(),
            store,
            dir.clone(),
            dir.join("logs"),
        )?;

        let detail = facade
            .start_new_session(CreateSessionRequest {
                profile: InspectionProfile::StandardInspection,
                shop_name: Some("Crash Test".into()),
                inspector_name: None,
                customer_name: None,
                advertised_spec: None,
            })
            .await?;
        let _ = facade
            .run_diagnostic_module(Some(&detail.session.id), "thermal_cooling_diagnostics", false)
            .await?;
        // Abruptly drop facade & SQLite connection while status is IN_PROGRESS (simulates forced kill)
        detail.session.id
    };

    // Reopen database & initialize new AppFacade -> WAL recovery must mark IN_PROGRESS as INTERRUPTED
    let recovered_store = SqliteStore::open(&db_path)?;
    let recovered_facade = AppFacade::initialize(
        hal.clone(),
        hal.clone(),
        hal.clone(),
        hal,
        recovered_store,
        dir.clone(),
        dir.join("logs"),
    )?;
    let rt = recovered_facade.runtime_info().await;
    assert_eq!(rt.recovered_interrupted_sessions, 1);

    let resumed = recovered_facade.open_session(&active_sid).await?;
    assert_eq!(resumed.session.status, SessionStatus::Interrupted);
    assert_eq!(recovered_facade.list_session_diagnostics(&active_sid)?.len(), 1);
    assert!(!recovered_facade.list_session_temperatures(&active_sid, 20)?.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn reliability_telemetry_and_scoring_soak_cycles_leave_no_stuck_locks() -> AppResult<()> {
    let dir = temp_workspace("soak_200");
    let hal = Arc::new(EdgeMockHal::new(EdgeScenario {
        multi_gpu: true,
        ..Default::default()
    }));
    let facade = build_facade_in_mem(hal, &dir)?;
    let detail = facade
        .start_new_session(CreateSessionRequest {
            profile: InspectionProfile::QuickCheck,
            shop_name: None,
            inspector_name: None,
            customer_name: None,
            advertised_spec: None,
        })
        .await?;

    // Record deterministic interactive outcome so scoring parses real session rows
    let _ = facade.record_interactive_outcome(
        Some(&detail.session.id),
        "usb_ports",
        InspectionCategory::PortsConnectivity,
        "usb_c_1",
        TestStatus::Pass,
        Severity::Info,
        ConfidenceLevel::High,
        "USB-C verified".into(),
        serde_json::json!({}),
        vec![],
    )?;

    for _ in 0..200 {
        let snap = facade.sample_live_telemetry().await?;
        assert_eq!(snap.gpus.len(), 2);
        let summary = facade.compute_session_scores(Some(&detail.session.id)).await?;
        assert!(summary.overall_health_score >= 0.0);
        let prog = facade.get_stress_progress().await;
        assert!(!prog.running);
    }

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn security_audit_tauri_csp_enforces_strict_offline_isolation() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let tauri_conf = manifest_dir
        .join("../../apps/pchc-desktop/src-tauri/tauri.conf.json");
    let raw = std::fs::read_to_string(&tauri_conf);
    assert!(raw.is_ok());
    if let Ok(text) = raw {
        assert!(text.contains("connect-src 'none'"));
        assert!(text.contains("default-src 'self'"));
        assert!(text.contains("script-src 'self'"));
        assert!(text.contains("object-src 'none'"));
        assert!(text.contains("frame-ancestors 'none'"));
    }
}
