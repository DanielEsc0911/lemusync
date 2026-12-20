import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/app/folder_picker.dart';
import 'package:lemusync/bridge/link/config_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/bridge/link/setup_model.dart';
import 'package:lemusync/screens/settings/advanced_page.dart';
import 'package:lemusync/screens/settings/emulators_page.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';

const _install = InstallDto(
  emulator: 'ryujinx',
  base: '/home/u/.config/Ryujinx',
  granted: true,
  needsGrant: [],
  accounts: [],
  saves: [],
);
const _failed = CallFailed<void>(
  dto.ConnectionState.failed(code: 'usage', message: 'bad'),
);

void main() {
  setUpAll(loadBrandFonts);

  Future<FakeDaemonLink> pump(
    WidgetTester t,
    Widget page, {
    FolderPicker? picker,
    InstallDto install = _install,
  }) async {
    t.view.physicalSize = const Size(600, 1400);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    final link = FakeDaemonLink();
    link.nextScan = CallOk(ScanDto(installs: [install]));
    link.configValues['grants'] = '["/home/u/.config"]';
    link.nextConfigList = const CallOk([
      ConfigEntryDto(
        key: 'ui.theme',
        value: ConfigValueDto(json: '"dark"'),
      ),
      ConfigEntryDto(
        key: 'leases.ttl_secs',
        value: ConfigValueDto(json: '300'),
      ),
      ConfigEntryDto(
        key: 'conflict_policy',
        value: ConfigValueDto(json: '"ask"'),
      ),
    ]);
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await t.pumpWidget(
      harness(c, page, width: 600, height: 1400, picker: picker),
    );
    await feed(t, link);
    await t.pumpAndSettle();
    return link;
  }

  group('emulators', () {
    testWidgets('lists installs, paths and grants', (t) async {
      await pump(t, const EmulatorsPage());
      expect(find.text('ryujinx'), findsOneWidget);
      expect(find.text('/home/u/.config/Ryujinx'), findsOneWidget);
      expect(find.text('/home/u/.config'), findsOneWidget);
    });

    testWidgets('a path that needs a grant is shown once', (t) async {
      await pump(
        t,
        const EmulatorsPage(),
        install: const InstallDto(
          emulator: 'dolphin',
          base: '/home/u/.local/share/dolphin-emu',
          granted: false,
          needsGrant: ['/home/u/.local/share/dolphin-emu'],
          accounts: [],
          saves: [],
        ),
      );
      expect(find.text('/home/u/.local/share/dolphin-emu'), findsOneWidget);
      expect(find.text('Needs a grant'), findsOneWidget);
    });

    testWidgets('override validates, saves and re-scans', (t) async {
      final link = await pump(t, const EmulatorsPage());
      link.nextConfigSet = const CallOk(null);
      await t.enterText(find.byKey(const ValueKey('root-ryujinx')), '/data/r');
      await t.tap(find.byKey(const ValueKey('root-save-ryujinx')));
      await t.pumpAndSettle();
      expect(link.calls, contains('config_set emulators.ryujinx.root /data/r'));
      expect(
        link.calls.indexOf(
          'scan',
          link.calls.indexOf('config_set emulators.ryujinx.root /data/r'),
        ),
        greaterThan(0),
      );
    });

    testWidgets('invalid path shows the coded error', (t) async {
      final link = await pump(t, const EmulatorsPage());
      link.nextConfigSet = _failed;
      await t.enterText(find.byKey(const ValueKey('root-ryujinx')), 'rel/..');
      await t.tap(find.byKey(const ValueKey('root-save-ryujinx')));
      await t.pumpAndSettle();
      expect(find.textContaining('usage'), findsWidgets);
      expect(link.calls.where((c) => c == 'scan').length, 1);
    });

    testWidgets('add emulator grants only after confirm', (t) async {
      final picker = FakeFolderPicker(directory: '/games/emu');
      final link = await pump(t, const EmulatorsPage(), picker: picker);
      link.nextGrantAdd = const CallOk('/games/emu');
      await t.tap(find.byKey(const ValueKey('add-emulator')));
      await t.pumpAndSettle();
      // Cancel, focused first: nothing is granted.
      await t.tap(find.text('Cancel'));
      await t.pumpAndSettle();
      expect(link.calls.any((c) => c.startsWith('grant_add')), isFalse);
      await t.tap(find.byKey(const ValueKey('add-emulator')));
      await t.pumpAndSettle();
      await t.tap(find.text('Grant access'));
      await t.pumpAndSettle();
      expect(link.calls, contains('grant_add /games/emu'));
      expect(
        link.calls.indexOf('scan', link.calls.indexOf('grant_add /games/emu')),
        greaterThan(0),
      );
    });
  });

  group('advanced', () {
    testWidgets('lists config sorted by key', (t) async {
      await pump(t, const AdvancedPage());
      final keys = ['conflict_policy', 'leases.ttl_secs', 'ui.theme'];
      final ys = [
        for (final k in keys) t.getTopLeft(find.byKey(ValueKey('cfg-$k'))).dy,
      ];
      expect(ys, [...ys]..sort());
    });

    testWidgets('theme selector writes ui.theme and refreshes', (t) async {
      final link = await pump(t, const AdvancedPage());
      link.nextConfigSet = const CallOk(null);
      link.calls.clear();
      await t.tap(find.byKey(const ValueKey('theme-hc-light')));
      await t.pumpAndSettle();
      expect(link.calls.first, 'config_set ui.theme hc-light');
      expect(link.calls, contains('config_get ui.theme'));
      expect(find.byType(AlertDialog), findsNothing);
    });

    testWidgets('the game art switch writes art.download', (t) async {
      final link = await pump(t, const AdvancedPage());
      link.nextConfigSet = const CallOk(null);
      link.calls.clear();
      expect(
        t.widget<Switch>(find.byKey(const ValueKey('art-download'))).value,
        isFalse,
      );
      expect(find.textContaining('libretro-thumbnails'), findsOneWidget);
      await t.tap(find.byKey(const ValueKey('art-download')));
      await t.pumpAndSettle();
      expect(link.calls.first, 'config_set art.download true');
      expect(find.byType(AlertDialog), findsNothing);
      expect(
        t.widget<Switch>(find.byKey(const ValueKey('art-download'))).value,
        isTrue,
      );
    });

    testWidgets('ttl out of range is rejected client side', (t) async {
      final link = await pump(t, const AdvancedPage());
      link.calls.clear();
      await t.enterText(find.byKey(const ValueKey('ttl-field')), '60');
      await t.tap(find.byKey(const ValueKey('ttl-save')));
      await t.pumpAndSettle();
      expect(find.byType(AlertDialog), findsNothing);
      expect(link.calls.any((c) => c.startsWith('config_set')), isFalse);
      expect(find.textContaining('120'), findsWidgets);
    });

    testWidgets('ttl needs confirm; cancel writes nothing', (t) async {
      final link = await pump(t, const AdvancedPage());
      link.nextConfigSet = const CallOk(null);
      link.calls.clear();
      await t.enterText(find.byKey(const ValueKey('ttl-field')), '600');
      await t.tap(find.byKey(const ValueKey('ttl-save')));
      await t.pumpAndSettle();
      await t.tap(find.text('Cancel'));
      await t.pumpAndSettle();
      expect(link.calls.any((c) => c.startsWith('config_set')), isFalse);
      await t.tap(find.byKey(const ValueKey('ttl-save')));
      await t.pumpAndSettle();
      await t.tap(find.text('Change'));
      await t.pumpAndSettle();
      expect(link.calls, contains('config_set leases.ttl_secs 600'));
    });

    testWidgets('daemon refusal of ttl is a coded error', (t) async {
      final link = await pump(t, const AdvancedPage());
      link.nextConfigSet = _failed;
      await t.enterText(find.byKey(const ValueKey('ttl-field')), '600');
      await t.tap(find.byKey(const ValueKey('ttl-save')));
      await t.pumpAndSettle();
      await t.tap(find.text('Change'));
      await t.pumpAndSettle();
      expect(find.textContaining('usage'), findsWidgets);
    });

    testWidgets('conflict policy needs confirm', (t) async {
      final link = await pump(t, const AdvancedPage());
      link.nextConfigSet = const CallOk(null);
      link.calls.clear();
      await t.tap(find.byKey(const ValueKey('policy-newest')));
      await t.pumpAndSettle();
      expect(link.calls.any((c) => c.startsWith('config_set')), isFalse);
      await t.tap(find.text('Change'));
      await t.pumpAndSettle();
      expect(link.calls, contains('config_set conflict_policy newest'));
    });
  });
}
