import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/doctor_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/screens/settings/settings_screen.dart';
import 'package:lemusync/screens/settings/storage_controller.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';

const _s3 =
    '{"kind":"s3","endpoint":"https://r2.example.com","bucket":"saves",'
    '"region":"auto","root":"lemusync","access_key_id":"AKIASECRETID",'
    '"secret_access_key":"TOPSECRET"}';

const _good = [
  HealthCheckDto(name: 'keystore', ok: true),
  HealthCheckDto(name: 'backend', ok: true),
  HealthCheckDto(name: 'repo', ok: true),
];

void main() {
  setUpAll(loadBrandFonts);

  group('controller', () {
    test('reads the provider, keeps only non-secret fields, probes', () async {
      final link = FakeDaemonLink()
        ..configValues['backend'] = _s3
        ..nextDoctor = const CallOk(_good);
      final s = StorageController(link);
      await s.load();
      expect(s.info!.kind, 's3');
      expect(s.info!.fields, {
        'endpoint': 'https://r2.example.com',
        'bucket': 'saves',
        'region': 'auto',
        'root': 'lemusync',
      });
      expect(s.healthy, isTrue);
      expect(link.calls, containsAllInOrder(['config_get backend', 'doctor']));
    });

    test('a failed check is a coded failure; skipped is not a cause', () async {
      final link = FakeDaemonLink()
        ..configValues['backend'] = _s3
        ..nextDoctor = const CallOk([
          HealthCheckDto(name: 'keystore', ok: true),
          HealthCheckDto(name: 'backend', ok: false, code: 'backend_auth'),
          HealthCheckDto(name: 'repo', ok: false, code: 'skipped'),
        ]);
      final s = StorageController(link);
      await s.load();
      expect(s.healthy, isFalse);
      expect(
        s.failure,
        const dto.ConnectionState.failed(code: 'backend_auth', message: ''),
      );
    });

    test('no backend: nothing to probe', () async {
      final link = FakeDaemonLink()..configValues['backend'] = 'null';
      final s = StorageController(link);
      await s.load();
      expect(s.loaded, isTrue);
      expect(s.info, isNull);
      expect(link.calls, isNot(contains('doctor')));
    });

    test('a failed probe call is a value', () async {
      final link = FakeDaemonLink()
        ..configValues['backend'] = _s3
        ..nextDoctor = const CallFailed(
          dto.ConnectionState.failed(code: 'backend_offline', message: 'x'),
        );
      final s = StorageController(link);
      await s.load();
      expect(s.probeError, isNotNull);
      expect(s.failure, isNotNull);
    });
  });

  group('page', () {
    Future<(FakeDaemonLink, AppController)> pump(
      WidgetTester t, {
      double width = 390,
      double height = 1000,
      String locale = 'en',
      String backend = _s3,
      CallResult<List<HealthCheckDto>> doctor = const CallOk(_good),
    }) async {
      t.view.physicalSize = Size(width, height);
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.reset);
      final link = FakeDaemonLink()
        ..configValues['backend'] = backend
        ..configValues['ui.language'] = '"system"'
        ..nextDoctor = doctor;
      final c = AppController(link)..start();
      addTearDown(c.dispose);
      await t.pumpWidget(
        harness(
          c,
          const SettingsScreen(),
          width: width,
          height: height,
          locale: locale,
        ),
      );
      await feed(t, link, connection: online);
      await t.tap(find.text(locale == 'es' ? 'Almacenamiento' : 'Storage'));
      await t.pumpAndSettle();
      return (link, c);
    }

    testWidgets('shows provider, fields, health, CLI hint, change note', (
      t,
    ) async {
      await pump(t);
      expect(find.text('S3-compatible'), findsOneWidget);
      expect(find.text('https://r2.example.com'), findsOneWidget);
      expect(find.text('saves'), findsOneWidget);
      expect(find.textContaining('answers'), findsOneWidget);
      expect(find.text('lemusync backend add …'), findsOneWidget);
      expect(find.text('Change provider'), findsOneWidget);
      expect(find.textContaining('later version'), findsOneWidget);
    });

    testWidgets('never displays secrets even when present', (t) async {
      await pump(t);
      expect(find.textContaining('TOPSECRET'), findsNothing);
      expect(find.textContaining('AKIASECRETID'), findsNothing);
    });

    testWidgets('Test connection probes again and shows a coded failure', (
      t,
    ) async {
      final (link, _) = await pump(t);
      link.nextDoctor = const CallOk([
        HealthCheckDto(name: 'keystore', ok: true),
        HealthCheckDto(name: 'backend', ok: false, code: 'backend_auth'),
        HealthCheckDto(name: 'repo', ok: false, code: 'skipped'),
      ]);
      await t.tap(find.text('Test connection'));
      await t.pumpAndSettle();
      expect(link.calls.where((x) => x == 'doctor').length, 2);
      expect(find.textContaining('rejected'), findsOneWidget);
      expect(find.textContaining('answers'), findsNothing);
    });

    testWidgets('no storage set up says so', (t) async {
      await pump(t, backend: 'null');
      expect(find.text('No storage is set up yet.'), findsOneWidget);
      expect(find.text('Test connection'), findsNothing);
    });
  });
}
