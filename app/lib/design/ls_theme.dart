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

/// The `theme` and `darkTheme` for [MaterialApp]. A high-contrast choice
/// fills both slots with its set so it shows whatever the OS asks for; the
/// OS high-contrast flag still picks the HC sets under `system`.
({ThemeData theme, ThemeData dark}) lsThemesFor(LsThemeSetting s) {
  if (s.highContrast) {
    final c = s.mode == ThemeMode.dark
        ? LsColors.darkHighContrast
        : LsColors.lightHighContrast;
    final t = lsTheme(c);
    return (theme: t, dark: t);
  }
  return (theme: lsTheme(LsColors.light), dark: lsTheme(LsColors.dark));
}
