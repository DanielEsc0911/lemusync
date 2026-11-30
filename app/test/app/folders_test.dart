import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/app/folder_picker.dart';
import 'package:lemusync/app/folders.dart';
import 'package:lemusync/bridge/host/error.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/screens/home/home_screen.dart';

import '../screens/harness.dart';
import '../support/fake_link.dart';
import '../support/fonts.dart';

class FakeFoldersApi implements FoldersApi {
  int count = 0;
  int pendingCalls = 0;
  int applyCalls = 0;
  Object? applyError;
  Object? pendingError;
  Completer<void>? applyGate;
  Completer<int>? pendingGate;
  FoldersReport report = const FoldersReport(
    applied: 2,
    skipped: 1,
    keptEmulator: 1,
    failedTrees: 1,
  );

  @override
  Future<int> pending() async {
    pendingCalls++;
    if (pendingError case final e?) throw e;
    if (pendingGate case final g?) return g.future;
    return count;
  }

  @override
  Future<FoldersReport> apply() async {
    applyCalls++;
    await applyGate?.future;
    if (applyError case final e?) throw e;
    count = 0;
    return report;
  }
}

void main() {
  setUpAll(loadBrandFonts);

  group('PlatformFolderPicker', () {
    const channel = MethodChannel('lemusync/folders');
    final calls = <MethodCall>[];
    Object? answer;

    setUp(() {
      calls.clear();
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, (call) async {
            calls.add(call);
            return answer;
          });
    });
    tearDown(
      () => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, null),
    );

    test('android sends the emulator id and maps false to cancelled', () async {
      final p = PlatformFolderPicker(platform: TargetPlatform.android);
      answer = true;
      expect(await p.pickEmulatorFolder('dolphin'), isTrue);
      expect(calls.single.method, 'pickTree');
      expect(calls.single.arguments, {'emulator': 'dolphin'});
      answer = false;
      expect(await p.pickEmulatorFolder('dolphin'), isFalse);
    });

    test('android flags', () {
      final p = PlatformFolderPicker(platform: TargetPlatform.android);
      expect(p.supportsLocalFolder, isFalse);
      expect(p.needsApply, isTrue);
    });

    test('desktop grants the chosen directory', () async {
      final granted = <String>[];
      final p = PlatformFolderPicker(
        platform: TargetPlatform.linux,
        chooser: () async => '/home/a/saves',
        grantAdd: (path) async {
          granted.add(path);
          return CallOk(path);
        },
      );
      expect(await p.pickEmulatorFolder('dolphin'), isTrue);
      expect(granted, ['/home/a/saves']);
      expect(calls, isEmpty);
      expect(p.supportsLocalFolder, isTrue);
      expect(p.needsApply, isFalse);
      expect(await p.pickDirectory(), '/home/a/saves');
    });

    test('a throwing chooser reads as cancelled', () async {
      final p = PlatformFolderPicker(
        platform: TargetPlatform.linux,
        chooser: () async => throw StateError('x'),
        grantAdd: (path) async => CallOk(path),
      );
      expect(await p.pickEmulatorFolder('dolphin'), isFalse);
      expect(await p.pickDirectory(), isNull);
    });

    test('a throwing grant reads as refused', () async {
      final p = PlatformFolderPicker(
        platform: TargetPlatform.linux,
        chooser: () async => '/x',
        grantAdd: (path) async => throw StateError('x'),
      );
      expect(await p.pickEmulatorFolder('dolphin'), isFalse);
    });

    test('a PlatformException on the channel reads as false', () async {
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(
            channel,
            (call) async => throw PlatformException(code: 'x'),
          );
      final p = PlatformFolderPicker(platform: TargetPlatform.android);
      expect(await p.pickEmulatorFolder('dolphin'), isFalse);
    });

    test('desktop cancelled grants nothing', () async {
      var granted = false;
      final p = PlatformFolderPicker(
        platform: TargetPlatform.macOS,
        chooser: () async => null,
        grantAdd: (path) async {
          granted = true;
          return CallOk(path);
        },
      );
      expect(await p.pickEmulatorFolder('dolphin'), isFalse);
      expect(granted, isFalse);
    });
  });

  group('FoldersController', () {
    test('disabled never calls the host', () async {
      final api = FakeFoldersApi()..count = 3;
      final f = FoldersController(api, enabled: false);
      await f.refresh();
      expect(api.pendingCalls, 0);
      expect(f.pending, 0);
    });

    test('refreshes when the sync stamp changes, not otherwise', () async {
      final api = FakeFoldersApi()..count = 2;
      final f = FoldersController(api, enabled: true);
      f.onSyncStamp(BigInt.one);
      await Future<void>.delayed(Duration.zero);
      expect(f.pending, 2);
      f.onSyncStamp(BigInt.one);
      await Future<void>.delayed(Duration.zero);
      expect(api.pendingCalls, 1);
      f.onSyncStamp(BigInt.two);
      await Future<void>.delayed(Duration.zero);
      expect(api.pendingCalls, 2);
    });

    test('a host error reads as a value', () async {
      final api = FakeFoldersApi()..applyError = HostError.tree;
      final f = FoldersController(api, enabled: true);
      final out = await f.apply();
      expect(out, isA<ApplyFailed>());
      expect((out as ApplyFailed).error, HostError.tree);
    });
  });

  group('FoldersController races', () {
    test('a second apply while applying is busy, host called once', () async {
      final api = FakeFoldersApi()
        ..count = 1
        ..applyGate = Completer<void>();
      final f = FoldersController(api, enabled: true);
      final first = f.apply();
      final second = await f.apply();
      expect(second, isA<ApplyFailed>());
      expect((second as ApplyFailed).busy, isTrue);
      api.applyGate!.complete();
      expect(await first, isA<ApplyDone>());
      expect(api.applyCalls, 1);
      expect(f.applying, isFalse);
    });

    test('still applying during the post-apply refresh', () async {
      final api = FakeFoldersApi()..count = 1;
      final f = FoldersController(api, enabled: true);
      await f.refresh();
      api.pendingGate = Completer<int>();
      final first = f.apply();
      await Future<void>.delayed(Duration.zero);
      await Future<void>.delayed(Duration.zero);
      expect(f.applying, isTrue);
      final second = await f.apply();
      expect((second as ApplyFailed).busy, isTrue);
      expect(api.applyCalls, 1);
      api.pendingGate!.complete(0);
      await first;
      expect(f.applying, isFalse);
      expect(f.pending, 0);
    });

    test('a host error keeps the last count and sets lastError', () async {
      final api = FakeFoldersApi()..count = 4;
      final f = FoldersController(api, enabled: true);
      await f.refresh();
      api.pendingError = HostError.tree;
      await f.refresh();
      expect(f.pending, 4);
      expect(f.lastError, HostError.tree);
      api.pendingError = null;
      await f.refresh();
      expect(f.lastError, isNull);
    });

    test('an older response never overwrites a newer one', () async {
      final api = FakeFoldersApi();
      final f = FoldersController(api, enabled: true);
      final slow = Completer<int>();
      api.pendingGate = slow;
      final older = f.refresh();
      api.pendingGate = null;
      api.count = 7;
      await f.refresh();
      expect(f.pending, 7);
      slow.complete(1);
      await older;
      expect(f.pending, 7);
    });
  });

  group('Home Apply banner', () {
    late FakeDaemonLink link;
    late AppController c;
    late FakeFoldersApi api;
    late FoldersController folders;

    Future<void> pump(WidgetTester t, {String locale = 'en'}) async {
      link = FakeDaemonLink();
      c = AppController(link)..start();
      folders = FoldersController(api, enabled: true);
      addTearDown(c.dispose);
      addTearDown(folders.dispose);
      await t.pumpWidget(
        harness(
          c,
          HomeScreen(clock: () => now),
          locale: locale,
          folders: folders,
          height: 1200,
        ),
      );
      await feed(t, link, st: status(dto.StateDto.synced));
      await folders.refresh();
      await t.pump();
    }

    setUp(() => api = FakeFoldersApi());

    testWidgets('hidden at 0', (t) async {
      await pump(t);
      expect(find.text('Apply'), findsNothing);
    });

    testWidgets('shown with the count; Cancel calls nothing', (t) async {
      api.count = 3;
      await pump(t);
      await folders.refresh();
      await t.pump();
      expect(
        find.text(
          '3 saves are ready for Dolphin. Close Dolphin, then tap Apply.',
        ),
        findsOneWidget,
      );
      await t.tap(find.text('Apply'));
      await t.pumpAndSettle();
      expect(find.textContaining('Close Dolphin first'), findsOneWidget);
      await t.tap(find.text('Cancel'));
      await t.pumpAndSettle();
      expect(api.applyCalls, 0);
    });

    testWidgets('Confirm applies once and shows the result', (t) async {
      api.count = 3;
      await pump(t);
      await folders.refresh();
      await t.pump();
      await t.tap(find.text('Apply'));
      await t.pumpAndSettle();
      await t.tap(
        find.descendant(
          of: find.byType(AlertDialog),
          matching: find.text('Apply'),
        ),
      );
      await t.pumpAndSettle();
      expect(api.applyCalls, 1);
      expect(find.text('2 saves applied.'), findsOneWidget);
      expect(find.textContaining('could not be written yet'), findsOneWidget);
      expect(find.textContaining('changed by Dolphin'), findsOneWidget);
      expect(find.textContaining('1 folder could not'), findsOneWidget);
    });

    testWidgets('Cancel has focus when the dialog opens', (t) async {
      api.count = 1;
      await pump(t);
      await t.tap(find.text('Apply'));
      await t.pumpAndSettle();
      final cancel = find.widgetWithText(TextButton, 'Cancel');
      final ctx = FocusManager.instance.primaryFocus!.context!;
      expect(
        find.descendant(of: cancel, matching: find.byWidget(ctx.widget)),
        findsWidgets,
      );
      expect(
        find.descendant(
          of: find.byType(AlertDialog),
          matching: find.byType(FilledButton),
        ),
        findsOneWidget,
      );
    });

    testWidgets('the hero says saves wait for Dolphin', (t) async {
      api.count = 2;
      await pump(t);
      expect(
        find.text('2 saves are synced to storage but waiting for Dolphin.'),
        findsOneWidget,
      );
    });

    testWidgets('dismiss clears the result; new pending clears it', (t) async {
      api.count = 3;
      await pump(t);
      Future<void> applyIt() async {
        await t.tap(find.text('Apply'));
        await t.pumpAndSettle();
        await t.tap(
          find.descendant(
            of: find.byType(AlertDialog),
            matching: find.text('Apply'),
          ),
        );
        await t.pumpAndSettle();
      }

      await applyIt();
      expect(find.text('2 saves applied.'), findsOneWidget);
      await t.tap(find.text('Dismiss'));
      await t.pump();
      expect(find.text('2 saves applied.'), findsNothing);
      api.count = 1;
      await folders.refresh();
      await t.pump();
      await applyIt();
      expect(find.text('2 saves applied.'), findsOneWidget);
      api.count = 5;
      await folders.refresh();
      await t.pump();
      expect(find.text('2 saves applied.'), findsNothing);
    });

    testWidgets('a refresh error shows a small error line', (t) async {
      api.count = 1;
      await pump(t);
      api.pendingError = HostError.tree;
      await folders.refresh();
      await t.pump();
      expect(
        find.textContaining('could not be read or written'),
        findsOneWidget,
      );
      expect(find.textContaining('1 save is ready'), findsOneWidget);
    });

    testWidgets('error code becomes text', (t) async {
      api
        ..count = 1
        ..applyError = HostError.tree;
      await pump(t);
      await folders.refresh();
      await t.pump();
      await t.tap(find.text('Apply'));
      await t.pumpAndSettle();
      await t.tap(
        find.descendant(
          of: find.byType(AlertDialog),
          matching: find.text('Apply'),
        ),
      );
      await t.pumpAndSettle();
      expect(
        find.text(
          "The emulator's folder could not be read or written. Choose it again.",
        ),
        findsOneWidget,
      );
    });
  });
}
