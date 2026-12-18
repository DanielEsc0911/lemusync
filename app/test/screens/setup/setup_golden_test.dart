@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/app/folder_picker.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/bridge/link/setup_model.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/screens/setup/map_accounts_step.dart';
import 'package:lemusync/screens/setup/secret_steps.dart';
import 'package:lemusync/screens/setup/setup_controller.dart';
import 'package:lemusync/screens/setup/storage_step.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../../support/golden.dart';

void main() {
  setUpAll(loadBrandFonts);

  const light = {'light': LsColors.light};

  testWidgets('setup_storage', (t) async {
    final link = FakeDaemonLink()
      ..nextBackendAdd = const CallFailed(
        dto.ConnectionState.failed(code: 'backend_auth', message: 'raw'),
      );
    final s =
        SetupController(link, FakeFolderPicker(), start: SetupStep.storage)
          ..edit(
            endpoint: 'https://acct.r2.cloudflarestorage.com',
            bucket: 'saves',
            accessKeyId: 'AKIAEXAMPLE',
          );
    await t.runAsync(() => s.addS3('x'));
    await goldenMatrix(
      t,
      'setup_storage',
      () => SizedBox(
        width: 390,
        height: 844,
        child: StorageStep(setup: s, of: 9),
      ),
      sizes: const [Size(390, 844)],
      themes: light,
    );
  }, skip: !Platform.isLinux);

  testWidgets('setup_recovery_key', (t) async {
    final link = FakeDaemonLink()
      ..nextInit = const CallOk(
        InitDto(
          device: 'deck',
          recoveryKey: 'ABCD-EFGH-JKLM-NPQR-STUV-WXYZ-2345-6789',
        ),
      );
    final s = SetupController(
      link,
      FakeFolderPicker(),
      start: SetupStep.passphrase,
    );
    await t.runAsync(() => s.createRepo('pw'));
    await goldenMatrix(
      t,
      'setup_recovery_key',
      () => SizedBox(
        width: 390,
        height: 844,
        child: RecoveryKeyStep(setup: s, of: 9),
      ),
      sizes: const [Size(390, 844)],
      themes: light,
    );
  }, skip: !Platform.isLinux);
  testWidgets('setup_map_accounts', (t) async {
    final link = FakeDaemonLink()
      ..nextBackendAdd = const CallOk<void>(null)
      ..nextJoin = const CallOk('phone')
      ..next = const dto.Snapshot(
        connection: dto.ConnectionState.online(daemonVersion: '1'),
        players: ['Daniel'],
      )
      ..nextScan = const CallOk(
        ScanDto(
          installs: [
            InstallDto(
              emulator: 'Dolphin',
              base: '/mirror',
              granted: true,
              needsGrant: [],
              accounts: [AccountDto(id: 'default')],
              saves: [],
            ),
          ],
        ),
      );
    final s = SetupController(link, FakeFolderPicker())..beginJoin();
    await t.runAsync(() async {
      s.localPath = '/storage';
      await s.addLocal();
      await s.joinRepo('passphrase', recovery: false);
      s.next();
      await s.scan();
      s.next();
      await s.loadPlayers();
    });
    await goldenMatrix(
      t,
      'setup_map_accounts',
      () => ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 600),
        child: MapAccountsStep(setup: s),
      ),
      sizes: const [Size(390, 844), Size(900, 1000)],
      locales: const [Locale('en')],
      themes: light,
    );
  }, skip: !Platform.isLinux);
}
