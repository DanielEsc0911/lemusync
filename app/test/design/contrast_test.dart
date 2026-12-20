import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/design/tokens/colors.g.dart';

double _ratio(Color a, Color b) {
  final la = a.computeLuminance(), lb = b.computeLuminance();
  return (math.max(la, lb) + 0.05) / (math.min(la, lb) + 0.05);
}

void main() {
  const themes = {
    'light': LsColors.light,
    'dark': LsColors.dark,
    'lightHighContrast': LsColors.lightHighContrast,
    'darkHighContrast': LsColors.darkHighContrast,
  };

  for (final MapEntry(key: name, value: c) in themes.entries) {
    final hc = name.endsWith('HighContrast');
    final text = hc ? 7.0 : 4.5;
    final ui = hc ? 4.5 : 3.0;
    final surfaces = {
      'surface': c.surface,
      'surfaceSunken': c.surfaceSunken,
      'surfaceRaised': c.surfaceRaised,
    };

    test('text pairs meet AA ($name)', () {
      final fails = <String>[];
      void check(String label, Color fg, Color bg, double min) {
        final r = _ratio(fg, bg);
        if (r < min) fails.add('$label ${r.toStringAsFixed(2)} < $min');
      }

      for (final MapEntry(key: s, value: bg) in surfaces.entries) {
        check('onSurface/$s', c.onSurface, bg, text);
        check('onSurfaceMuted/$s', c.onSurfaceMuted, bg, text);
      }
      check('onAccent/accent', c.onAccent, c.accent, text);
      check('onSynced/synced', c.onSynced, c.synced, text);
      check('onSyncing/syncing', c.onSyncing, c.syncing, text);
      check('onAttention/attention', c.onAttention, c.attention, text);
      check('onDanger/danger', c.onDanger, c.danger, text);
      check('onOffline/offline', c.onOffline, c.offline, text);
      for (final (i, tint) in [
        c.artTint1,
        c.artTint2,
        c.artTint3,
        c.artTint4,
        c.artTint5,
        c.artTint6,
      ].indexed) {
        check('onArtTint/artTint${i + 1}', c.onArtTint, tint, text);
      }
      // Roles that also draw text on a surface: text buttons (accent), error
      // text (danger) and status words.
      final asText = {
        'accent': c.accent,
        'danger': c.danger,
        'synced': c.synced,
        'syncing': c.syncing,
        'attention': c.attention,
        'offline': c.offline,
      };
      for (final MapEntry(key: f, value: fg) in asText.entries) {
        for (final MapEntry(key: s, value: bg) in surfaces.entries) {
          check('$f(text)/$s', fg, bg, text);
        }
      }
      expect(fails, isEmpty);
    });

    test('ui glyphs and outlines meet 3:1 ($name)', () {
      final fails = <String>[];
      final fgs = {
        'accent': c.accent,
        'focus': c.focus,
        'synced': c.synced,
        'syncing': c.syncing,
        'attention': c.attention,
        'danger': c.danger,
        'offline': c.offline,
        'outline': c.outline,
        'bevelLight': c.bevelLight,
        'bevelDark': c.bevelDark,
      };
      for (final MapEntry(key: f, value: fg) in fgs.entries) {
        for (final MapEntry(key: s, value: bg) in surfaces.entries) {
          final r = _ratio(fg, bg);
          if (r < ui) fails.add('$f/$s ${r.toStringAsFixed(2)} < $ui');
        }
      }
      expect(fails, isEmpty);
    });
  }
}
