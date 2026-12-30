package dev.h82.plaud.example

import android.bluetooth.BluetoothAdapter
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.location.LocationManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavDestination.Companion.hierarchy
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.NavHostController
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.navigation
import androidx.navigation.compose.rememberNavController
import kotlinx.coroutines.flow.drop

class MainActivity : ComponentActivity() {
    private val session get() = (application as PlaudApplication).session
    private val radioState = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            session.visible(true)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        volumeControlStream = android.media.AudioManager.STREAM_MUSIC
        setContent { PlaudTheme { PlaudApp(session) } }
    }

    override fun onStart() {
        super.onStart()
        ContextCompat.registerReceiver(
            this,
            radioState,
            IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED).apply {
                addAction(LocationManager.MODE_CHANGED_ACTION)
            },
            ContextCompat.RECEIVER_EXPORTED,
        )
        session.visible(true)
    }

    override fun onResume() {
        super.onResume()
        session.visible(true)
    }

    override fun onStop() {
        unregisterReceiver(radioState)
        session.visible(false)
        super.onStop()
    }
}

private enum class Tab(val graph: String, val route: String, val label: Int, val icon: Int) {
    RECORDINGS("library", "recordings", R.string.recordings, R.drawable.ic_recordings),
    DEVICE("recorder", "device", R.string.device, R.drawable.ic_device),
    SETTINGS("preferences", "settings", R.string.settings, R.drawable.ic_settings),
}

@Composable
private fun PlaudTheme(content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val context = LocalContext.current
    val colors = when {
        Build.VERSION.SDK_INT >= 31 && dark -> dynamicDarkColorScheme(context)
        Build.VERSION.SDK_INT >= 31 -> dynamicLightColorScheme(context)
        dark -> darkColorScheme()
        else -> lightColorScheme()
    }
    MaterialTheme(colorScheme = colors, content = content)
}

@Composable
internal fun PlaudApp(session: PlaudSession) {
    val state by session.state.collectAsStateWithLifecycle()
    Surface(
        Modifier.fillMaxSize().safeDrawingPadding().imePadding(),
        color = MaterialTheme.colorScheme.background,
    ) {
        when (state.stage) {
            Stage.STARTING -> Page(R.string.app_name) {
                Busy(R.string.app_initializing)
            }
            Stage.FAILED -> Page(R.string.app_name) {
                ProblemText(R.string.start_failed)
                PrimaryButton(R.string.try_again, onClick = session::initialize, enabled = !state.working)
                ConfirmAction(
                    R.string.sign_out, R.string.sign_out_title, R.string.sign_out_text,
                    onConfirm = session::resetUnreadableAccount, enabled = !state.working, danger = true,
                )
            }
            Stage.WELCOME -> Onboarding(state, session)
            Stage.CHOOSE -> {
                val recovery = rememberBluetoothRecovery(session)
                ChooseDevice(state, session, recovery)
            }
            Stage.READY -> LibraryNavigation(state, session)
        }
    }
}

@Composable
private fun Onboarding(state: SessionState, session: PlaudSession) {
    val nav = rememberNavController()
    NavHost(nav, startDestination = "welcome") {
        composable("welcome") {
            WelcomeScreen(state, session) {
                session.clearIssue()
                nav.navigate("sign-in")
            }
        }
        composable("sign-in") {
            SignInScreen(state, session) {
                session.clearIssue()
                nav.popBackStack()
            }
        }
    }
}

@Composable
private fun LibraryNavigation(state: SessionState, session: PlaudSession) {
    val nav = rememberNavController()
    val recovery = rememberBluetoothRecovery(session)
    val entry by nav.currentBackStackEntryAsState()
    val destination = entry?.destination
    val activeTab = Tab.entries.find { tab -> destination?.hierarchy?.any { it.route == tab.graph } == true }
    val tabRoot = destination?.route == activeTab?.route
    val wide = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.width.toDp() >= 720.dp }
    val context = LocalContext.current
    // The first destination can appear after reconnection has already failed.
    LaunchedEffect(nav) {
        nav.currentBackStackEntryFlow.drop(1).collect { session.clearIssue() }
    }
    val goBack: () -> Unit = { nav.popBackStack() }

    Row(Modifier.fillMaxSize()) {
        if (wide && tabRoot) {
            NavigationRail(windowInsets = WindowInsets(0, 0, 0, 0)) {
                Tab.entries.forEach { tab ->
                    NavigationRailItem(
                        selected = tab == activeTab,
                        onClick = { nav.select(tab) },
                        icon = { Graphic(tab.icon) },
                        label = { Text(stringResource(tab.label)) },
                    )
                }
            }
        }
        Scaffold(
            modifier = Modifier.weight(1f),
            contentWindowInsets = WindowInsets(0, 0, 0, 0),
            bottomBar = {
                if (!wide && tabRoot) NavigationBar(windowInsets = WindowInsets(0, 0, 0, 0)) {
                    Tab.entries.forEach { tab ->
                        NavigationBarItem(
                            selected = tab == activeTab,
                            onClick = { nav.select(tab) },
                            icon = { Graphic(tab.icon) },
                            label = { Text(stringResource(tab.label)) },
                        )
                    }
                }
            },
        ) { padding ->
            NavHost(
                nav,
                startDestination = Tab.RECORDINGS.graph,
                modifier = Modifier.padding(padding),
            ) {
                navigation(startDestination = Tab.RECORDINGS.route, route = Tab.RECORDINGS.graph) {
                    composable("recordings") {
                        RecordingsScreen(state, session, recovery, openDevice = { nav.select(Tab.DEVICE) }) { id ->
                            nav.navigate("recording/$id")
                        }
                    }
                    composable("recording/{id}") { screen ->
                        RecordingScreen(
                            screen.arguments?.getString("id")?.toUIntOrNull(),
                            state,
                            session,
                            goBack,
                            onRename = { id -> nav.navigate("rename?sessionId=$id") },
                            onShare = { file, title -> shareRecording(context, file, title) },
                        )
                    }
                }
                navigation(startDestination = Tab.DEVICE.route, route = Tab.DEVICE.graph) {
                    composable("device") { DeviceScreen(state, session, recovery) { nav.navigate("rename") } }
                }
                composable(
                    "rename?sessionId={sessionId}",
                    arguments = listOf(androidx.navigation.navArgument("sessionId") {
                        type = androidx.navigation.NavType.StringType
                        nullable = true
                        defaultValue = null
                    }),
                ) { screen ->
                    RenameScreen(screen.arguments?.getString("sessionId")?.toUIntOrNull(), state, session, goBack)
                }
                navigation(startDestination = Tab.SETTINGS.route, route = Tab.SETTINGS.graph) {
                    composable("settings") { SettingsScreen(state, session) { nav.navigate("trash") } }
                    composable("trash") { TrashScreen(state, session, goBack) }
                }
            }
        }
    }
}

private fun NavHostController.select(tab: Tab) {
    if (currentDestination?.hierarchy?.any { it.route == tab.graph } == true) return
    navigate(tab.graph) {
        popUpTo(graph.findStartDestination().id) { saveState = true }
        launchSingleTop = true
        restoreState = true
    }
}
