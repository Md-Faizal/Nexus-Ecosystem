use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FitnessScore {
    pub fitness_pct: f32,        // 0.0 to 100.0%
    pub tier: String,            // "cloud" | "edge"
    pub is_cloud: bool,
    pub ram_headroom_pct: f32,   // 0.0 to 100.0%
    pub cpu_headroom_pct: f32,   // 0.0 to 100.0%
    pub network_health_pct: f32, // 0.0 to 100.0%
    pub services_healthy: bool,
    pub free_ram_mb: u64,
    pub total_ram_mb: u64,
    pub cpu_usage_pct: f32,
    pub role_label: String,      // "👑 Active Coordinator" | "⚡ Warm Quorum Standby" | "🛡️ Edge Worker"
    pub timestamp: u64,
}

impl FitnessScore {
    pub fn calculate(
        total_ram_mb: u64,
        used_ram_mb: u64,
        cpu_usage_pct: f32,
        is_cloud: bool,
        all_clouds_dark: bool,
        services_healthy: bool,
    ) -> Self {
        let computed = nexus_protocol::compute_fitness_score(
            total_ram_mb,
            used_ram_mb,
            cpu_usage_pct,
            is_cloud,
            all_clouds_dark,
            services_healthy,
        );

        Self {
            fitness_pct: computed.fitness_pct,
            tier: computed.tier,
            is_cloud: computed.is_cloud,
            ram_headroom_pct: computed.ram_headroom_pct,
            cpu_headroom_pct: computed.cpu_headroom_pct,
            network_health_pct: computed.network_health_pct,
            services_healthy: computed.services_healthy,
            free_ram_mb: computed.free_ram_mb,
            total_ram_mb: computed.total_ram_mb,
            cpu_usage_pct: computed.cpu_usage_pct,
            role_label: computed.role_label,
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        }
    }

    /// Autodetects whether the current node is running in the cloud or local edge
    pub fn detect_is_cloud() -> bool {
        if let Ok(v) = std::env::var("NEXUS_TIER") {
            return v.eq_ignore_ascii_case("cloud");
        }
        if let Ok(v) = std::env::var("NEXUS_IS_CLOUD") {
            return v == "1" || v.eq_ignore_ascii_case("true");
        }

        #[cfg(target_os = "linux")]
        {
            if let Ok(product) = std::fs::read_to_string("/sys/class/dmi/id/product_name") {
                let p = product.to_lowercase();
                if p.contains("kvm") || p.contains("google") || p.contains("oracle") || p.contains("qemu") || p.contains("amazon") {
                    return true;
                }
            }
            if let Ok(vendor) = std::fs::read_to_string("/sys/class/dmi/id/sys_vendor") {
                let v = vendor.to_lowercase();
                if v.contains("google") || v.contains("oracle") || v.contains("qemu") {
                    return true;
                }
            }
        }

        false
    }
}
