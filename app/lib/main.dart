import 'dart:async';

import 'package:flutter/material.dart';

import 'app/app_controller.dart';
import 'app/app_scope.dart';
import 'app/app_shell.dart';
import 'app/daemon_link.dart';
import 'app/deep_link.dart';
import 'app/destination.dart';
import 'app/folder_picker.dart';
import 'app/folders.dart';
import 'bridge/frb_generated.dart';
import 'design/licenses.dart';
import 'design/ls_theme.dart';
import 'l10n/generated/app_localizations.dart';
import 'screens/activity/activity_screen.dart';
import 'screens/devices/devices_screen.dart';
import 'screens/games/games_screen.dart';
import 'screens/home/home_screen.dart';
import 'screens/settings/settings_screen.dart';

/// [args] are the Dart entrypoint arguments: the first may be a
/// `lemusync://` link (the tray's "Open library" passes `lemusync://games`).
Future<void> main(List<String> args) async {
  WidgetsFlutterBinding.ensureInitialized();
  await RustLib.init();
  registerBrandLicenses();
  runApp(LemuSyncApp(link: FrbDaemonLink(), initial: initialDestination(args)));
}

/// Root widget: owns the [AppController] built over [link] and the current
/// destination, which starts at [initial] and follows forwarded links.
class LemuSyncApp extends StatefulWidget {
  const LemuSyncApp({
    super.key,
    required this.link,
    this.locale,
    this.initial = Destination.home,
    this.picker,
    this.folders,
  });

  /// Folder picking; null builds the platform one.
  final FolderPicker? picker;

  /// Pending saves and Apply; null builds the platform one.
  final FoldersController? folders;

  final DaemonLink link;

  /// The destination shown first (from a `lemusync://` link).
  final Destination initial;

  /// Forces a locale (tests, user override). Null follows the OS.
  final Locale? locale;

  @override
  State<LemuSyncApp> createState() => _LemuSyncAppState();
}

class _LemuSyncAppState extends State<LemuSyncApp> {
  late final AppController _controller = AppController(widget.link)..start();
  late final FolderPicker _picker =
      widget.picker ?? PlatformFolderPicker(grantAdd: widget.link.grantAdd);
  late final FoldersController _folders =
      widget.folders ??
      FoldersController(HostFoldersApi(), enabled: _picker.needsApply);
  late final ValueNotifier<Destination> _destination = ValueNotifier(
    builtOrHome(widget.initial),
  );

  @override
  void initState() {
    super.initState();
    unawaited(_controller.refreshUiConfig());
    listenForLinks((d) => _destination.value = builtOrHome(d));
  }

  @override
  void dispose() {
    stopLinks();
    _destination.dispose();
    _controller.dispose();
    if (widget.folders == null) _folders.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AppScope(
      controller: _controller,
      folders: _folders,
      picker: _picker,
      // Only a theme or language change rebuilds the root (F2).
      child: ValueListenableBuilder<UiSettings>(
        valueListenable: _controller.uiSettings,
        builder: (context, ui, _) {
          final themes = lsThemesFor(ui.theme);
          return MaterialApp(
            debugShowCheckedModeBanner: false,
            onGenerateTitle: (context) => AppLocalizations.of(context).appTitle,
            locale: widget.locale ?? ui.locale,
            themeMode: ui.theme.mode,
            theme: themes.theme,
            darkTheme: themes.dark,
            highContrastTheme: themes.highContrast,
            highContrastDarkTheme: themes.highContrastDark,
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: AppLocalizations.supportedLocales,
            home: ValueListenableBuilder<Destination>(
              valueListenable: _destination,
              builder: (context, current, _) => AppShell(
                current: current,
                onSelect: (d) => _destination.value = d,
                body: switch (current) {
                  Destination.games => const GamesScreen(),
                  Destination.activity => const ActivityScreen(),
                  Destination.devices => DevicesScreen(
                    // No link to a Settings that is not built (F2).
                    onOpenSettings:
                        builtDestinations.contains(Destination.settings)
                        ? () => _destination.value = Destination.settings
                        : null,
                  ),
                  Destination.settings => const SettingsScreen(),
                  // Unbuilt destinations never get here (builtOrHome).
                  _ => const HomeScreen(),
                },
              ),
            ),
          );
        },
      ),
    );
  }
}
