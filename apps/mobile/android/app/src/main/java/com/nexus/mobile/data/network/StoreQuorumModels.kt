package com.nexus.mobile.data.network

data class StorePortItem(
    val hostPort: Int,
    val containerPort: Int,
    val protocol: String,
    val publicTunnel: Boolean = false,
)

data class StoreNodeInstallItem(
    val nodeId: String,
    val appId: String,
    val installedVersion: String,
    val containerStatus: String,
    val lastSyncedEpoch: Long,
    val isActiveWriter: Boolean,
)

data class StoreAppItem(
    val id: String,
    val name: String,
    val description: String,
    val longDescription: String = "",
    val developer: String = "Nexus Fleet",
    val changelog: String = "",
    val tags: List<String> = emptyList(),
    val diskSizeMb: Long = 256L,
    val launchUrl: String? = null,
    val repoUrl: String? = null,
    val category: String,
    val dockerImage: String,
    val supportedArches: List<String>,
    val version: String,
    val latestDbEpoch: Long,
    val activeLeaderNode: String?,
    val minRamMb: Long,
    val isCoreThree: Boolean,
    val ports: List<StorePortItem>,
    val installations: List<StoreNodeInstallItem>,
)

data class OverflowPolicyConfig(
    val policy: String = "outage_only",
    val cpuThresholdPct: Float = 85f,
    val ramThresholdPct: Float = 85f,
    val fitnessFloorPct: Float = 45f,
)

data class QuorumCandidateItem(
    val nodeId: String,
    val tier: String,
    val arch: String,
    val online: Boolean,
    val fitnessPct: Float,
    val cpuUsagePct: Float,
    val ramUsedPct: Float,
    val dbEpoch: Long,
)

data class QuorumStatusInfo(
    val term: Long,
    val allCloudsDark: Boolean,
    val overflowActive: Boolean,
    val policy: OverflowPolicyConfig,
    val clusterLeaderId: String?,
    val clusterLeaderTier: String?,
    val clusterLeaderScore: Float?,
    val clusterLeaderEpoch: Long?,
    val candidates: List<QuorumCandidateItem>,
)
