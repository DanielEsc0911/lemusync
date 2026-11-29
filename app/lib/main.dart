import 'package:flutter/material.dart';

import 'app/app_controller.dart';
import 'app/app_scope.dart';
import 'app/app_shell.dart';
import 'app/daemon_link.dart';
import 'app/deep_link.dart';
import 'app/destination.dart';
import 'bridge/frb_generated.dart';
import 'design/licenses.dart';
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
  });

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
  late final ValueNotifier<Destination> _destination = ValueNotifier(
    widget.initial,
  );

  @override
  void initState() {
    super.initState();
    listenForLinks((d) => _destination.value = d);
  }

  @override
  void dispose() {
    stopLinks();
    _destination.dispose();
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AppScope(
      controller: _controller,
      child: MaterialApp(
        onGenerateTitle: (context) => AppLocalizations.of(context).appTitle,
        locale: widget.locale,
        theme: lsTheme(LsColors.light),
        darkTheme: lsTheme(LsColors.dark),
        highContrastTheme: lsTheme(LsColors.lightHighContrast),
        highContrastDarkTheme: lsTheme(LsColors.darkHighContrast),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        home: ValueListenableBuilder<Destination>(
          valueListenable: _destination,
          builder: (context, current, _) => AppShell(
            current: current,
            onSelect: (d) => _destination.value = d,
            body: switch (current) {
              Destination.home => const HomeScreen(),
              Destination.games => const GamesScreen(),
            },
          ),
        ),
      ),
    );
  }
}
