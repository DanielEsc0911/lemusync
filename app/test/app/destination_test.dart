import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/destination.dart';
import 'package:lemusync/l10n/generated/app_localizations.dart';

void main() {
  test('order is the spec order and digits are index + 1', () {
    expect(Destination.values, [
      Destination.home,
      Destination.games,
      Destination.activity,
      Destination.devices,
      Destination.settings,
    ]);
    expect(Destination.values.map((d) => d.shortcutDigit), [1, 2, 3, 4, 5]);
  });

  test('icons are distinct', () {
    final icons = Destination.values.map((d) => d.icon).toSet();
    expect(icons.length, Destination.values.length);
  });

  test('labels in en and es', () async {
    final en = await AppLocalizations.delegate.load(const Locale('en'));
    final es = await AppLocalizations.delegate.load(const Locale('es'));
    expect(Destination.values.map((d) => d.label(en)), [
      'Home',
      'Games',
      'Activity',
      'Devices',
      'Settings',
    ]);
    expect(Destination.values.map((d) => d.label(es)), [
      'Inicio',
      'Juegos',
      'Actividad',
      'Dispositivos',
      'Ajustes',
    ]);
  });
}
