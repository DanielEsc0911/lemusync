import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/app/folder_picker.dart';
import 'package:lemusync/bridge/link/calls.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/bridge/link/setup_model.dart';
import 'package:lemusync/design/components/secret_field.dart';
import 'package:lemusync/screens/home/home_screen.dart';
import 'package:lemusync/screens/setup/setup_controller.dart';
import 'package:lemusync/screens/setup/setup_flow.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';

const _ok = CallOk<void>(null);

void main() {
  setUpAll(loadBrandFonts);

  late FakeDaemonLink link;
  late AppController app;
  late FakeFolderPicker picker;

  setUp(() {
    link = FakeDaemonLink();
    app = AppController(link)..start();
    picker = FakeFolderPicker();
  });
  tearDown(() => app.dispose());

  Future<SetupController> pumpFlow(
    WidgetTester t, {
    SetupStep start = SetupStep.welcome,
    String locale = 'en',
  }) async {
    final s = SetupController(link, picker, start: start);
    await t.pumpWidget(
      harness(
        app,
        SetupFlow(setup: s),
        picker: picker,
        locale: locale,
        height: 1200,
      ),
    );
    return s;
  }

  Future<void> fillStorage(WidgetTester t) async {
    await t.enterText(find.widgetWithText(TextField, 'Endpoint'), 'https://e');
    await t.enterText(find.widgetWithText(TextField, 'Bucket'), 'b');
    await t.enterText(find.widgetWithText(TextField, 'Access key ID'), 'AK');
    await t.enterText(
      find.widgetWithText(TextField, 'Secret access key'),
      'sekret',
    );
    await t.pump();
  }

  testWidgets('Welcome goes to Storage and Storage back to Welcome', (t) async {
    final s = await pumpFlow(t);
    await t.tap(find.text('Create a new repo'));
    await t.pump();
    expect(s.step, SetupStep.storage);
    expect(find.text('Step 2 of 9'), findsOneWidget);
    await t.tap(find.text('Back'));
    await t.pump();
    expect(s.step, SetupStep.welcome);
  });

  testWidgets('a failed probe stays on Storage with text and CLI line', (
    t,
  ) async {
    final s = await pumpFlow(t, start: SetupStep.storage);
    await fillStorage(t);
    link.nextBackendAdd = const CallFailed(
      dto.ConnectionState.failed(code: 'backend_auth', message: 'raw'),
    );
    await t.tap(find.text('Test and continue'));
    await t.pump();
    await t.pump();
    expect(s.step, SetupStep.storage);
    expect(find.textContaining('rejected the login'), findsOneWidget);
    expect(find.text('lemusync backend add s3'), findsOneWidget);
    expect(find.textContaining('raw'), findsNothing);
    // The secret was cleared after its call, the other values stay.
    final secret = t.widget<SecretField>(find.byType(SecretField));
    expect(secret.controller!.text, isEmpty);
    expect(find.widgetWithText(TextField, 'Bucket'), findsOneWidget);
    expect(s.bucket, 'b');
  });

  testWidgets('no CLI line on Android and no local folder option', (t) async {
    picker = FakeFolderPicker(supportsLocalFolder: false, needsApply: true);
    await pumpFlow(t, start: SetupStep.storage);
    expect(find.text('Local folder'), findsNothing);
    await fillStorage(t);
    link.nextBackendAdd = const CallFailed(
      dto.ConnectionState.failed(code: 'backend_offline', message: ''),
    );
    await t.tap(find.text('Test and continue'));
    await t.pump();
    await t.pump();
    expect(find.textContaining("Can't reach the storage"), findsOneWidget);
    expect(find.text('lemusync backend add s3'), findsNothing);
  });

  testWidgets('desktop offers the local folder', (t) async {
    final s = await pumpFlow(t, start: SetupStep.storage);
    picker.directory = '/saves';
    await t.tap(find.text('Local folder'));
    await t.pump();
    await t.tap(find.text('Choose a folder'));
    await t.pump();
    expect(find.text('/saves'), findsOneWidget);
    link.nextBackendAdd = _ok;
    await t.tap(find.text('Test and continue'));
    await t.pump();
    await t.pump();
    expect(s.step, SetupStep.passphrase);
  });

  testWidgets('the passphrase is typed twice and cleared after init', (
    t,
  ) async {
    final s = await pumpFlow(t, start: SetupStep.passphrase);
    await t.enterText(
      find.widgetWithText(TextField, 'Passphrase'),
      'longenough',
    );
    await t.enterText(
      find.widgetWithText(TextField, 'Repeat the passphrase'),
      'different1',
    );
    await t.pump();
    expect(find.text("The passphrases don't match."), findsOneWidget);
    expect(
      t
          .widget<FilledButton>(
            find.widgetWithText(FilledButton, 'Create the repo'),
          )
          .onPressed,
      isNull,
    );
    await t.enterText(
      find.widgetWithText(TextField, 'Repeat the passphrase'),
      'longenough',
    );
    await t.pump();
    link.nextInit = const CallOk(InitDto(device: 'deck', recoveryKey: 'RK-1'));
    await t.tap(find.text('Create the repo'));
    await t.pump();
    await t.pump();
    expect(s.step, SetupStep.recoveryKey);
    expect(link.calls.join(), isNot(contains('longenough')));
  });

  testWidgets('the recovery key cannot be skipped', (t) async {
    final s = await pumpFlow(t, start: SetupStep.passphrase);
    link.nextInit = const CallOk(InitDto(device: 'deck', recoveryKey: 'RK-1'));
    await s.createRepo('pw');
    await t.pump();
    expect(find.text('RK-1'), findsOneWidget);
    expect(find.text('Back'), findsNothing);
    FilledButton next() =>
        t.widget<FilledButton>(find.widgetWithText(FilledButton, 'Next'));
    expect(next().onPressed, isNull);
    // System back does nothing here.
    await t.binding.handlePopRoute();
    await t.pump();
    expect(s.step, SetupStep.recoveryKey);
    await t.tap(find.text('I saved it'));
    await t.pump();
    expect(next().onPressed, isNotNull);
    await t.tap(find.widgetWithText(FilledButton, 'Next'));
    await t.pump();
    expect(s.step, SetupStep.you);
    expect(s.recoveryKey, isNull);
    expect(find.text('RK-1'), findsNothing);
  });

  testWidgets('You adds the player, This device shows the name', (t) async {
    final s = await pumpFlow(t, start: SetupStep.passphrase);
    link.nextInit = const CallOk(InitDto(device: 'deck', recoveryKey: 'RK'));
    await s.createRepo('pw');
    s.acknowledgeRecoveryKey();
    await t.pump();
    link.nextPlayersAdd = _ok;
    await t.enterText(find.widgetWithText(TextField, 'Player name'), 'Ana');
    await t.pump();
    await t.tap(find.text('Next'));
    await t.pump();
    await t.pump();
    expect(link.calls.last, 'players_add Ana');
    expect(s.step, SetupStep.device);
    expect(find.text('deck'), findsOneWidget);
    await t.tap(find.text('Back'));
    await t.pump();
    expect(
      t
          .widget<TextField>(find.widgetWithText(TextField, 'Player name'))
          .controller!
          .text,
      'Ana',
    );
  });

  testWidgets('desktop: grant with one tap, add a folder', (t) async {
    link.nextScan = const CallOk(
      ScanDto(
        installs: [
          InstallDto(
            emulator: 'Cemu',
            base: '/b',
            granted: false,
            needsGrant: ['/home/u/cemu'],
            accounts: [],
            saves: [],
          ),
        ],
      ),
    );
    final s = await pumpFlow(t, start: SetupStep.emulators);
    await t.pump();
    await t.pump();
    expect(find.text('Allow /home/u/cemu'), findsOneWidget);
    link.nextGrantAdd = const CallOk('/home/u/cemu');
    await t.tap(find.text('Allow /home/u/cemu'));
    await t.pump();
    await t.pump();
    expect(
      link.calls,
      containsAllInOrder(['scan', 'grant_add /home/u/cemu', 'scan']),
    );
    await t.tap(find.text('Add a folder'));
    await t.pump();
    expect(picker.picked, ['']);
    expect(s.step, SetupStep.emulators);
  });

  testWidgets('Android: Choose Dolphin\'s folder, then scan again', (t) async {
    picker = FakeFolderPicker(supportsLocalFolder: false, needsApply: true);
    link.nextScan = const CallOk(ScanDto(installs: []));
    await pumpFlow(t, start: SetupStep.emulators);
    await t.pump();
    await t.pump();
    expect(find.text("Choose Dolphin's folder"), findsOneWidget);
    expect(find.text('Add a folder'), findsNothing);
    expect(find.text('lemusync scan'), findsNothing);
    link.nextScan = const CallOk(
      ScanDto(
        installs: [
          InstallDto(
            emulator: 'dolphin',
            base: '/mirror',
            granted: true,
            needsGrant: [],
            accounts: [AccountDto(id: 'main')],
            saves: [],
          ),
        ],
      ),
    );
    await t.tap(find.text("Choose Dolphin's folder"));
    await t.pump();
    await t.pump();
    expect(picker.picked, ['dolphin']);
    expect(link.calls, ['scan', 'scan']);
    expect(find.text("Choose Dolphin's folder"), findsNothing);
  });

  testWidgets('Games found lists the saves read-only', (t) async {
    link.nextScan = CallOk(
      ScanDto(
        installs: [
          InstallDto(
            emulator: 'Dolphin',
            base: '/b',
            granted: true,
            needsGrant: const [],
            accounts: [],
            saves: [
              SaveDto(
                game: 'GALE01',
                account: 'a',
                orphaned: false,
                files: 3,
                bytes: BigInt.one,
              ),
            ],
          ),
        ],
      ),
    );
    final s = await pumpFlow(t, start: SetupStep.emulators);
    await t.pump();
    await t.pump();
    await t.tap(find.text('Next'));
    await t.pump();
    expect(s.step, SetupStep.games);
    expect(find.text('GALE01: 3 files'), findsOneWidget);
  });

  testWidgets('Join finds Dolphin before mapping and confirms replacement', (
    t,
  ) async {
    picker = FakeFolderPicker(supportsLocalFolder: false, needsApply: true);
    link.next = const dto.Snapshot(connection: online, players: ['Daniel']);
    link.nextBackendAdd = _ok;
    link.nextJoin = const CallOk('phone');
    link.nextScan = const CallOk(
      ScanDto(
        installs: [
          InstallDto(
            emulator: 'dolphin',
            base: '/mirror',
            granted: true,
            needsGrant: [],
            accounts: [AccountDto(id: 'default')],
            saves: [],
          ),
        ],
      ),
    );
    await pumpFlow(t);
    await t.tap(find.text('Join an existing repo'));
    await t.pumpAndSettle();
    await fillStorage(t);
    await t.tap(find.text('Test and continue'));
    await t.pumpAndSettle();
    await t.tap(find.text('Use a recovery key'));
    await t.pumpAndSettle();
    await t.enterText(find.widgetWithText(TextField, 'Recovery key'), 'rk');
    await t.pumpAndSettle();
    await t.tap(find.text('Join repo'));
    await t.pumpAndSettle();
    expect(find.text('phone'), findsOneWidget);
    expect(link.calls, contains('join_recovery'));
    await t.tap(find.widgetWithText(FilledButton, 'Next'));
    await t.pumpAndSettle();
    expect(link.calls.last, 'scan');
    await t.tap(find.widgetWithText(FilledButton, 'Next'));
    await t.pumpAndSettle();
    expect(find.text('Step 6 of 7'), findsOneWidget);
    expect(find.text('Daniel'), findsOneWidget);

    link.nextAccountsMap = const CallOk(
      MapOutcomeDto.needsChoice(games: ['GZ2E01']),
    );
    await t.tap(find.text('Map account'));
    await t.pumpAndSettle();
    expect(find.textContaining('GZ2E01'), findsOneWidget);
    expect(link.calls.last, 'accounts_map Daniel dolphin default ask');
    await t.tap(find.text('Replace local saves'));
    await t.pumpAndSettle();
    expect(link.calls.last, 'accounts_map Daniel dolphin default ask');
    link.nextAccountsMap = const CallOk(MapOutcomeDto.mapped());
    await t.tap(find.widgetWithText(FilledButton, 'Replace local saves'));
    await t.pumpAndSettle();
    expect(link.calls.last, 'accounts_map Daniel dolphin default replace');
    expect(find.textContaining('is mapped to Daniel'), findsOneWidget);
    await t.tap(find.widgetWithText(FilledButton, 'Next'));
    await t.pumpAndSettle();
    expect(find.text('Start the first sync'), findsOneWidget);
  });

  testWidgets('Initial sync confirms, shows progress, then Finish', (t) async {
    final s = await pumpFlow(t, start: SetupStep.sync);
    link.nextConfirmFirstSync = _ok;
    final sync = Completer<SyncNow>();
    link.pendingSyncNow = sync.future;
    expect(find.text('Finish'), findsNothing);
    await t.tap(find.text('Start the first sync'));
    await t.pump();
    await t.pump();
    expect(link.calls, ['confirm_first_sync']);
    expect(s.syncStarted, isFalse);
    expect(link.syncNowCalls, 1);
    expect(find.text('Syncing your saves…'), findsOneWidget);
    sync.complete(const SyncNow.done());
    link.emit(dto.LinkEvent.status(status(dto.StateDto.synced, lastSyncMs: 1)));
    await t.pump();
    expect(s.syncStarted, isTrue);
    expect(find.text('Everything is synced.'), findsOneWidget);
    expect(find.text('Finish'), findsOneWidget);
  });

  testWidgets('Home not set up: Set up opens the flow; CLI hidden on Android', (
    t,
  ) async {
    Future<void> home({FolderPicker? p}) async {
      await t.pumpWidget(
        harness(app, const HomeScreen(), picker: p, height: 900),
      );
      link.emit(
        dto.LinkEvent.snapshot(
          dto.Snapshot(
            connection: online,
            status: status(
              dto.StateDto.error,
              error: dto.ErrorKindDto.notSetUp,
            ),
            players: const [],
          ),
        ),
      );
      await t.pump();
    }

    await home();
    expect(find.text('lemusync init'), findsOneWidget);
    await t.tap(find.widgetWithText(FilledButton, 'Set up LemuSync'));
    await t.pumpAndSettle();
    expect(find.text('Welcome to LemuSync'), findsOneWidget);

    await t.pumpWidget(const SizedBox());
    await home(
      p: FakeFolderPicker(supportsLocalFolder: false, needsApply: true),
    );
    expect(find.text('lemusync init'), findsNothing);
    expect(
      find.widgetWithText(FilledButton, 'Set up LemuSync'),
      findsOneWidget,
    );
  });

  testWidgets('Home with a repo but no player offers to finish setup', (
    t,
  ) async {
    await t.pumpWidget(harness(app, const HomeScreen(), height: 900));
    link.emit(
      dto.LinkEvent.snapshot(
        dto.Snapshot(
          connection: online,
          status: status(dto.StateDto.synced),
          players: const [],
        ),
      ),
    );
    await t.pump();
    await t.tap(find.text('Finish setting up'));
    await t.pumpAndSettle();
    expect(find.text('Who plays here?'), findsOneWidget);
  });
  testWidgets('a joined Android device can retry a missing Dolphin grant', (
    t,
  ) async {
    picker = FakeFolderPicker(supportsLocalFolder: false, needsApply: true);
    link.next = dto.Snapshot(
      connection: online,
      status: status(dto.StateDto.synced),
      players: const ['Daniel'],
    );
    link.nextScan = const CallOk(ScanDto(installs: []));
    await t.pumpWidget(
      harness(app, const HomeScreen(), picker: picker, height: 900),
    );
    link.emit(dto.LinkEvent.snapshot(link.next));
    await t.pumpAndSettle();
    await t.tap(find.text('Finish setting up'));
    await t.pumpAndSettle();
    expect(find.text("Choose Dolphin's folder"), findsOneWidget);
    expect(link.calls.where((c) => !c.startsWith('config_get')), ['scan']);
    expect(find.text('Join an existing repo'), findsNothing);

    await t.binding.handlePopRoute();
    await t.pumpAndSettle();
    expect(find.text('Finish setting up'), findsOneWidget);
  });
  testWidgets('Home reopens Dolphin setup even when its grant is saved', (
    t,
  ) async {
    picker = FakeFolderPicker(supportsLocalFolder: false, needsApply: true)
      ..hasGrant = true;
    link.next = dto.Snapshot(
      connection: online,
      status: status(dto.StateDto.synced),
      players: const ['Daniel'],
    );
    link.nextScan = const CallOk(ScanDto(installs: []));
    await t.pumpWidget(
      harness(app, const HomeScreen(), picker: picker, height: 900),
    );
    link.emit(dto.LinkEvent.snapshot(link.next));
    await t.pumpAndSettle();
    await t.tap(find.text('Dolphin setup'));
    await t.pumpAndSettle();
    expect(find.text('Find emulators'), findsOneWidget);
    expect(link.calls.where((c) => !c.startsWith('config_get')), ['scan']);
  });
}
