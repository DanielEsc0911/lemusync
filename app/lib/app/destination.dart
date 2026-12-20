import 'package:flutter/widgets.dart';

import '../design/icons.dart';
import '../l10n/generated/app_localizations.dart';

/// The places the shell shows, in the spec's order on every platform (F3).
/// The shell shows only `builtDestinations` (app_shell.dart); the shortcut
/// digit is `index + 1`.
enum Destination { home, games, activity, devices, settings }

extension DestinationInfo on Destination {
  IconData get icon => switch (this) {
    Destination.home => LsIcons.home,
    Destination.games => LsIcons.games,
    Destination.activity => LsIcons.activity,
    Destination.devices => LsIcons.devices,
    Destination.settings => LsIcons.settings,
  };

  String label(AppLocalizations l10n) => switch (this) {
    Destination.home => l10n.navHome,
    Destination.games => l10n.navGames,
    Destination.activity => l10n.navActivity,
    Destination.devices => l10n.navDevices,
    Destination.settings => l10n.navSettings,
  };

  /// Ctrl/Cmd + this digit selects the destination.
  int get shortcutDigit => index + 1;
}
