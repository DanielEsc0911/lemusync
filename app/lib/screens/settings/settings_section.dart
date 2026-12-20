import 'package:flutter/widgets.dart';

import '../../design/icons.dart';
import '../../l10n/generated/app_localizations.dart';
import 'about_page.dart';
import 'advanced_page.dart';
import 'emulators_page.dart';
import 'language_page.dart';
import 'notifications_page.dart';
import 'players_page.dart';
import 'storage_page.dart';

/// The sections of Settings, in the navigation spec's order.
enum SettingsSection {
  players,
  storage,
  emulators,
  notifications,
  language,
  advanced,
  about,
}

extension SettingsSectionInfo on SettingsSection {
  IconData get icon => switch (this) {
    SettingsSection.players => LsIcons.users,
    SettingsSection.storage => LsIcons.cloud,
    SettingsSection.emulators => LsIcons.games,
    SettingsSection.notifications => LsIcons.bell,
    SettingsSection.language => LsIcons.language,
    SettingsSection.advanced => LsIcons.sliders,
    SettingsSection.about => LsIcons.info,
  };

  String label(AppLocalizations l) => switch (this) {
    SettingsSection.players => l.settingsPlayers,
    SettingsSection.storage => l.settingsStorage,
    SettingsSection.emulators => l.settingsEmulators,
    SettingsSection.notifications => l.settingsNotifications,
    SettingsSection.language => l.settingsLanguage,
    SettingsSection.advanced => l.settingsAdvanced,
    SettingsSection.about => l.settingsAbout,
  };
}

/// The route table: section to its page. Each page is its own file and owns
/// its controller, so a section task edits only its own files, never this
/// table or the shell.
Widget settingsPage(SettingsSection section) => switch (section) {
  SettingsSection.players => const PlayersPage(),
  SettingsSection.storage => const StoragePage(),
  SettingsSection.emulators => const EmulatorsPage(),
  SettingsSection.notifications => const NotificationsPage(),
  SettingsSection.language => const LanguagePage(),
  SettingsSection.advanced => const AdvancedPage(),
  SettingsSection.about => const AboutPage(),
};
