@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/folder_picker.dart';
import 'package:lemusync/app/folders.dart';
import 'package:lemusync/bridge/host/error.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/main.dart';

import '../screens/harness.dart';
import '../support/fake_link.dart';
import '../support/fonts.dart';

/// The app root with `ui.theme` set in config shows that theme whatever the
/// OS asks for (D69): the end-to-end check of the theme variants. Each shot is
/// a connected, set-up Home (synced, two recent games), not the connecting
/// gate.
///
/// Exception to "goldens use `pump()` only": MaterialApp animates a theme
/// change over a fixed 200 ms (users keep it), so the test pumps past it in
/// two 400 ms steps before the shot: one step finishes the theme but leaves
/// widgets that animate their own style (a button label) in the old theme.
void main() {
  setUpAll(loadBrandFonts);

  for (final theme in ['hc-light', 'hc-dark', 'dark']) {
    testWidgets('app root with ui.theme=$theme', (t) async {
      t.view.physicalSize = const Size(900, 700);
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.reset);
      final st = status(
        dto.StateDto.synced,
        lastSyncMs: _ago(const Duration(minutes: 5)),
      );
      // The app's own startup snapshot() must answer what feed() sends, or the
      // order the two land in decides the shot (no players → "finish setup").
      final link = FakeDaemonLink()
        ..configValues['ui.theme'] = '"$theme"'
        ..configValues['ui.language'] = '"es"'
        ..next = dto.Snapshot(
          connection: online,
          status: st,
          device: 'deck',
          players: const ['Daniel'],
        );
      await t.pumpWidget(
        LemuSyncApp(
          link: link,
          folders: FoldersController(_NoFolders(), enabled: false),
          // flutter_test reports Android, so the real picker would start the
          // Android-only Dolphin check, whose answer races the shot.
          picker: FakeFolderPicker(needsApply: false),
        ),
      );
      await feed(
        t,
        link,
        st: st,
        recent: [
          recentGame(
            'botw-key',
            name: 'Breath of the Wild',
            ms: _ago(const Duration(hours: 2)),
          ),
          recentGame(
            'mk8-key',
            name: 'Mario Kart 8',
            ms: _ago(const Duration(days: 1)),
          ),
        ],
      );
      await t.runAsync(() => Future<void>.delayed(Duration.zero));
      await t.pump();
      // Two steps: the theme lerp ends first, then widgets that animate their
      // own style toward the new theme (a button's label) need a frame to start
      // and their own 200 ms to finish.
      await t.pump(const Duration(milliseconds: 400)); // theme animation
      await t.pump(
        const Duration(milliseconds: 400),
      ); // per-widget style animations
      await expectLater(
        find.byType(MaterialApp),
        matchesGoldenFile('goldens/ui_config.$theme.es.900x700.png'),
      );
    }, skip: !Platform.isLinux);
  }
}

/// Relative times in the shot read against the real clock, so they come from it.
int _ago(Duration d) =>
    DateTime.now().millisecondsSinceEpoch - d.inMilliseconds;

class _NoFolders implements FoldersApi {
  @override
  Future<int> pending() async => 0;
  @override
  Future<FoldersReport> apply() async => const FoldersReport(
    applied: 0,
    skipped: 0,
    keptEmulator: 0,
    failedTrees: 0,
  );
}
