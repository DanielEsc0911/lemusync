import 'package:flutter/material.dart';

import 'theme.dart';
import 'tokens/colors.g.dart';

/// What `ui.theme` asks for (config-and-cli §Config keys): a mode and
/// whether the high-contrast token sets apply.
typedef LsThemeSetting = ({ThemeMode mode, bool highContrast});

const LsThemeSetting lsThemeSystem = (
  mode: ThemeMode.system,
  highContrast: false,
);

/// Maps a decoded `ui.theme` value to a setting. Anything unknown or absent
/// is `system`, never an error.
LsThemeSetting lsThemeSetting(Object? value) => switch (value) {
  'light' => (mode: ThemeMode.light, highContrast: false),
  'dark' => (mode: ThemeMode.dark, highContrast: false),
  'hc-light' => (mode: ThemeMode.light, highContrast: true),
  'hc-dark' => (mode: ThemeMode.dark, highContrast: true),
  _ => lsThemeSystem,
};

/// The four theme slots of [MaterialApp] for one setting.
typedef LsMaterialThemes = ({
  ThemeData theme,
  ThemeData dark,
  ThemeData? highContrast,
  ThemeData? highContrastDark,
});

final Map<LsThemeSetting, LsMaterialThemes> _themeCache = {};

/// The slots for [s]. A high-contrast choice fills both `theme` and `dark`
/// with its set so it shows whatever the OS asks for; under `system` the OS
/// high-contrast flag still picks the HC sets. Memoised per setting: equal
/// settings give the same [ThemeData] instances, so nothing rebuilds (F2).
LsMaterialThemes lsThemesFor(LsThemeSetting s) =>
    _themeCache.putIfAbsent(s, () {
      if (s.highContrast) {
        final c = s.mode == ThemeMode.dark
            ? LsColors.darkHighContrast
            : LsColors.lightHighContrast;
        final t = lsTheme(c);
        return (theme: t, dark: t, highContrast: null, highContrastDark: null);
      }
      final system = s.mode == ThemeMode.system;
      return (
        theme: lsTheme(LsColors.light),
        dark: lsTheme(LsColors.dark),
        highContrast: system ? lsTheme(LsColors.lightHighContrast) : null,
        highContrastDark: system ? lsTheme(LsColors.darkHighContrast) : null,
      );
    });
