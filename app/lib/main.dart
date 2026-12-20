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
import 'design/theme.dart';
import 'design/tokens/colors.g.dart';
import 'l10n/generated/app_localizations.dart';
import 'screens/games/games_screen.dart';
import 'screens/home/home_screen.dart';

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
    _controller.addListener(_onController);
    unawaited(_controller.refreshUiConfig());
    listenForLinks((d) => _destination.value = builtOrHome(d));
  }

  void _onController() => setState(() {});

  @override
  void dispose() {
    stopLinks();
    _controller.removeListener(_onController);
    _destination.dispose();
    _controller.dispose();
    if (widget.folders == null) _folders.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final themes = lsThemesFor((
      mode: _controller.themeMode,
      highContrast: _controller.highContrast,
    ));
    return AppScope(
      controller: _controller,
      folders: _folders,
      picker: _picker,
      child: MaterialApp(
        onGenerateTitle: (context) => AppLocalizations.of(context).appTitle,
        locale: widget.locale ?? _controller.locale,
        themeMode: _controller.themeMode,
        theme: themes.theme,
        darkTheme: themes.dark,
        highContrastTheme: _controller.themeMode == ThemeMode.system
            ? lsTheme(LsColors.lightHighContrast)
            : null,
        highContrastDarkTheme: _controller.themeMode == ThemeMode.system
            ? lsTheme(LsColors.darkHighContrast)
            : null,
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        home: ValueListenableBuilder<Destination>(
          valueListenable: _destination,
          builder: (context, current, _) => AppShell(
            current: current,
            onSelect: (d) => _destination.value = d,
            body: switch (current) {
              Destination.games => const GamesScreen(),
              // Unbuilt destinations never get here (builtOrHome).
              _ => const HomeScreen(),
            },
          ),
        ),
      ),
    );
  }
}
