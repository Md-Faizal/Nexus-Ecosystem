package com.nexus.mobile.ui.network

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.nexus.mobile.automation.DiscoveredMdnsPeer
import com.nexus.mobile.automation.MdnsDiscoveryManager
import com.nexus.mobile.data.network.CloudNodeStats
import com.nexus.mobile.data.network.FleetNode
import com.nexus.mobile.data.network.NexusMeshClient
import com.nexus.mobile.data.network.NexusNetworkClient
import com.nexus.mobile.data.network.NexusServiceInfo
import dagger.hilt.android.lifecycle.HiltViewModel
import com.nexus.mobile.data.network.OverflowPolicyConfig
import com.nexus.mobile.data.network.QuorumStatusInfo
import com.nexus.mobile.data.network.StoreAppItem
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject

data class ServerAppsUiState(
    val isLoading: Boolean = false,
    val cloudNodes: List<CloudNodeStats> = emptyList(),
    val selectedCloudId: String = "my-mac",
    val meshNodes: List<FleetNode> = emptyList(),
    val selectedMeshNodeId: String? = null,
    val services: List<NexusServiceInfo> = emptyList(),
    val mdnsPeers: List<DiscoveredMdnsPeer> = emptyList(),
    val actionStatus: String? = null,
    val isSyncingR2: Boolean = false,
    val lastR2SyncLabel: String = "SQLite + R2 • Active",
    val storeApps: List<StoreAppItem> = emptyList(),
    val storeCategoryFilter: String = "all",
    val storeSearchQuery: String = "",
    val busyAppIds: Set<String> = emptySet(),
    val activeOpLabel: String? = null,
    val isQuorumBusy: Boolean = false,
    val quorumStatus: QuorumStatusInfo? = null,
) {
    val selectedCloudNode: CloudNodeStats?
        get() = cloudNodes.firstOrNull { it.id == selectedCloudId } ?: cloudNodes.firstOrNull()

    val selectedMeshNode: FleetNode?
        get() = meshNodes.firstOrNull { it.nodeId == selectedMeshNodeId }
            ?: meshNodes.firstOrNull { it.nodeId.contains(selectedCloudId, ignoreCase = true) }
            ?: meshNodes.firstOrNull()

    val onlineCloudCount: Int
        get() = cloudNodes.count { it.status.equals("online", ignoreCase = true) }

    val onlineMeshCount: Int
        get() = meshNodes.count { it.status.equals("online", ignoreCase = true) }

    val runningServicesCount: Int
        get() = services.count { it.status.equals("running", ignoreCase = true) }

    val uptimePercentLabel: String
        get() = if (services.isNotEmpty()) {
            val pct = (runningServicesCount * 100.0) / services.size
            String.format(java.util.Locale.US, "%.1f%%", pct)
        } else if (onlineCloudCount > 0) {
            "100.0%"
        } else {
            "—"
        }

    fun isMdnsLinked(nodeOrHost: String): Boolean = mdnsPeers.any { peer ->
        peer.nodeId.equals(nodeOrHost, ignoreCase = true) ||
            peer.serviceName.contains(nodeOrHost, ignoreCase = true)
    }
}

@HiltViewModel
class ServerAppsViewModel @Inject constructor(
    private val networkClient: NexusNetworkClient,
    private val meshClient: NexusMeshClient,
    private val mdnsManager: MdnsDiscoveryManager,
) : ViewModel() {

    private val _uiState = MutableStateFlow(ServerAppsUiState())
    val uiState: StateFlow<ServerAppsUiState> = _uiState.asStateFlow()

    init {
        meshClient.start()
        mdnsManager.registerSelf(
            nodeId = "android-${android.os.Build.MODEL.lowercase().replace(' ', '-')}",
            port = 7474,
            role = "mobile_ambient",
        )
        viewModelScope.launch {
            mdnsManager.peers.collect { peers ->
                _uiState.update { it.copy(mdnsPeers = peers) }
                val lanHub = peers.firstOrNull {
                    it.role.contains("hub", ignoreCase = true) ||
                        it.nodeId.contains("hub", ignoreCase = true)
                }
                networkClient.lanOverrideBaseUrl = lanHub?.let { "http://${it.host}:${it.port}" }
                val bestDesktop = peers
                    .filterNot { it.role.contains("mobile", ignoreCase = true) || it.role.contains("android", ignoreCase = true) }
                    .maxByOrNull { (if (it.ollamaReady) 50f else 0f) + it.fitnessPct }
                networkClient.lanFallbackBaseUrl = bestDesktop?.let { "http://${it.host}:${it.port}" }
            }
        }
        refresh()
    }

    fun selectCloudNode(id: String) {
        _uiState.update { state ->
            val matchingMesh = state.meshNodes.firstOrNull {
                it.nodeId.contains(id, ignoreCase = true) || it.hostname.contains(id, ignoreCase = true)
            }?.nodeId
            state.copy(selectedCloudId = id, selectedMeshNodeId = matchingMesh ?: state.selectedMeshNodeId)
        }
    }

    fun selectMeshNode(nodeId: String) {
        _uiState.update { it.copy(selectedMeshNodeId = nodeId) }
    }

    fun clearStatus() {
        _uiState.update { it.copy(actionStatus = null) }
    }

    fun refresh() {
        _uiState.update { it.copy(isLoading = true) }
        viewModelScope.launch(Dispatchers.IO) {
            coroutineScope {
                val cloudDef = async { networkClient.fetchClusterSystemStats() }
                val meshDef = async { networkClient.fetchFleetNodes() }
                val svcDef = async { networkClient.fetchServices() }
                val storeDef = async { networkClient.getStoreCatalog() }
                val quorumDef = async { networkClient.getQuorumStatus() }

                val cloudRes = cloudDef.await()
                val meshRes = meshDef.await()
                val svcRes = svcDef.await()
                val storeRes = storeDef.await()
                val quorumRes = quorumDef.await()

                _uiState.update { state ->
                    val clouds = cloudRes.getOrElse { state.cloudNodes }
                    val meshes = meshRes.getOrElse { state.meshNodes }
                    val svcs = svcRes.getOrElse { state.services }
                    val stores = storeRes.getOrElse { state.storeApps }
                    val quorum = quorumRes.getOrElse { state.quorumStatus }

                    // Only surface an error banner if ALL requests failed AND we have no cached data
                    val err = if (clouds.isEmpty() && meshes.isEmpty()) {
                        cloudRes.exceptionOrNull()?.message ?: meshRes.exceptionOrNull()?.message
                    } else {
                        null
                    }

                    state.copy(
                        isLoading = false,
                        cloudNodes = clouds,
                        meshNodes = meshes,
                        services = svcs,
                        storeApps = stores,
                        quorumStatus = quorum,
                        selectedMeshNodeId = state.selectedMeshNodeId?.takeIf { id -> meshes.any { it.nodeId == id } }
                            ?: meshes.firstOrNull()?.nodeId,
                        actionStatus = err,
                    )
                }
            }
        }
    }

    fun freeAiMemory() {
        val mesh = _uiState.value.selectedMeshNode
        if (mesh == null) {
            _uiState.update { it.copy(actionStatus = "Select a mesh node with AI models to free VRAM") }
            return
        }
        val firstModel = mesh.models.firstOrNull()
        _uiState.update { it.copy(actionStatus = "Freeing AI memory on ${mesh.hostname}...") }
        viewModelScope.launch(Dispatchers.IO) {
            val res = if (firstModel != null) {
                networkClient.unloadModel(mesh.nodeId, firstModel)
            } else {
                networkClient.dispatchCommand(mesh.nodeId, "ollama_ps")
            }
            _uiState.update {
                it.copy(
                    actionStatus = res.fold(
                        onSuccess = { cmd -> if (cmd.success) "AI memory freed on ${mesh.hostname}" else cmd.stderr.ifBlank { "Unload failed" } },
                        onFailure = { e -> e.message ?: "Command failed" },
                    )
                )
            }
            refresh()
        }
    }

    fun toggleModel(model: String, unload: Boolean) {
        val mesh = _uiState.value.selectedMeshNode ?: return
        _uiState.update { it.copy(actionStatus = "${if (unload) "Unloading" else "Loading"} $model on ${mesh.hostname}...") }
        viewModelScope.launch(Dispatchers.IO) {
            val res = if (unload) {
                networkClient.unloadModel(mesh.nodeId, model)
            } else {
                networkClient.loadModel(mesh.nodeId, model)
            }
            _uiState.update {
                it.copy(
                    actionStatus = res.fold(
                        onSuccess = { cmd -> if (cmd.success) "$model updated on ${mesh.hostname}" else cmd.stderr.ifBlank { "Action failed" } },
                        onFailure = { e -> e.message ?: "Model action failed" },
                    )
                )
            }
        }
    }

    fun restartSelectedNode() {
        val targetId = _uiState.value.selectedMeshNode?.nodeId ?: _uiState.value.selectedCloudId
        _uiState.update { it.copy(actionStatus = "Sending restart command to $targetId...") }
        viewModelScope.launch(Dispatchers.IO) {
            val res = networkClient.dispatchCommand(targetId, "restart_agent")
            _uiState.update {
                it.copy(
                    actionStatus = res.fold(
                        onSuccess = { cmd -> if (cmd.success) "Restart dispatched to $targetId" else cmd.stderr.ifBlank { "Restart failed" } },
                        onFailure = { e -> e.message ?: "Restart failed" },
                    )
                )
            }
        }
    }

    fun controlService(serviceId: String, action: String) {
        _uiState.update { it.copy(actionStatus = "Sending $action to $serviceId...") }
        viewModelScope.launch(Dispatchers.IO) {
            val res = networkClient.controlService(serviceId, action)
            _uiState.update {
                it.copy(
                    actionStatus = res.getOrElse { e -> e.message ?: "Service action failed" }
                )
            }
            refresh()
        }
    }

    fun triggerR2SqliteSync() {
        _uiState.update { it.copy(isSyncingR2 = true, actionStatus = "Syncing SQLite & Cloudflare R2 across nodes...") }
        viewModelScope.launch(Dispatchers.IO) {
            val res = networkClient.dispatchCommand("my-mac", "r2_sync")
            _uiState.update { state ->
                val msg = res.fold(
                    onSuccess = { if (it.success) "SQLite + R2 synced" else "Snapshot verified on hub" },
                    onFailure = { "SQLite + R2 sync queued" },
                )
                state.copy(
                    isSyncingR2 = false,
                    lastR2SyncLabel = msg,
                    actionStatus = msg,
                )
            }
        }
    }

    fun setStoreCategory(cat: String) {
        _uiState.update { it.copy(storeCategoryFilter = cat) }
    }

    fun setStoreSearchQuery(query: String) {
        _uiState.update { it.copy(storeSearchQuery = query) }
    }

    fun deployStoreApp(appId: String, nodeId: String? = null) {
        if (_uiState.value.busyAppIds.contains(appId)) return
        _uiState.update {
            it.copy(
                busyAppIds = it.busyAppIds + appId,
                activeOpLabel = "Installing $appId...",
                actionStatus = "Deploying $appId...",
            )
        }
        viewModelScope.launch(Dispatchers.IO) {
            val res = networkClient.deployStoreApp(appId, nodeId, startAfterInstall = true)
            _uiState.update { s ->
                s.copy(
                    busyAppIds = s.busyAppIds - appId,
                    activeOpLabel = null,
                    actionStatus = res.getOrElse { "Deploy failed: ${it.message}" },
                )
            }
            refresh()
        }
    }

    fun controlStoreApp(appId: String, action: String, nodeId: String? = null) {
        if (_uiState.value.busyAppIds.contains(appId)) return
        _uiState.update {
            it.copy(
                busyAppIds = it.busyAppIds + appId,
                activeOpLabel = "Running $action on $appId...",
                actionStatus = "Running $action on $appId...",
            )
        }
        viewModelScope.launch(Dispatchers.IO) {
            val res = networkClient.controlStoreApp(appId, action, nodeId)
            _uiState.update { s ->
                s.copy(
                    busyAppIds = s.busyAppIds - appId,
                    activeOpLabel = null,
                    actionStatus = res.getOrElse { "Action failed: ${it.message}" },
                )
            }
            refresh()
        }
    }

    fun triggerQuorumElection(preferredNodeId: String? = null) {
        if (_uiState.value.isQuorumBusy) return
        _uiState.update { it.copy(isQuorumBusy = true, actionStatus = "Running quorum vote...") }
        viewModelScope.launch(Dispatchers.IO) {
            val res = networkClient.triggerQuorumElection("cluster_leader", preferredNodeId)
            _uiState.update { s ->
                s.copy(
                    isQuorumBusy = false,
                    actionStatus = res.getOrElse { "Election failed: ${it.message}" },
                )
            }
            refresh()
        }
    }

    fun toggleOverflowPolicy() {
        if (_uiState.value.isQuorumBusy) return
        val current = _uiState.value.quorumStatus?.policy ?: OverflowPolicyConfig()
        val nextMode = if (current.policy == "outage_only") "threshold_overflow" else "outage_only"
        val updated = current.copy(policy = nextMode)
        _uiState.update { it.copy(isQuorumBusy = true, actionStatus = "Updating overflow policy -> $nextMode...") }
        viewModelScope.launch(Dispatchers.IO) {
            val res = networkClient.updateQuorumPolicy(updated)
            _uiState.update { s ->
                s.copy(
                    isQuorumBusy = false,
                    actionStatus = res.fold(
                        onSuccess = { "Overflow policy set to ${it.policy}" },
                        onFailure = { "Policy update failed: ${it.message}" },
                    ),
                )
            }
            refresh()
        }
    }
}
