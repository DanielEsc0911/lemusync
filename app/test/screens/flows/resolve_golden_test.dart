@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/app/folder_picker.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/screens/flows/resolve.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';
import 'resolve_test.dart' show conflict, moved;

void main() {
  setUpAll(loadBrandFonts);

  Future<void> shoot(
    WidgetTester t,
    String name, {
    required double width,
    required double height,
    bool android = false,
  }) async {
    t.view.physicalSize = Size(width, height);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    final link = FakeDaemonLink()
      ..nextConflicts = CallOk([conflict()])
      ..nextResolve = CallOk(moved());
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(
      t,
      link,
      st: status(dto.StateDto.attention, lastSyncMs: 1, conflicts: 1),
    );
    await t.pump();
    await t.pumpWidget(
      harness(
        c,
        ResolvePage(conflict: conflict(), clock: () => now),
        width: width,
        height: height,
        picker: android ? FakeFolderPicker(needsApply: true) : null,
        disableAnimations: true,
      ),
    );
    await t.pump();
    if (android) {
      await t.tap(find.text('Keep this one').first);
      await t.pumpAndSettle();
      await t.tap(find.text('Keep this version'));
      await t.pumpAndSettle();
    }
    await expectLater(
      find.byType(MaterialApp),
      matchesGoldenFile('goldens/$name.png'),
    );
  }

  for (final (w, h) in [(390.0, 844.0), (900.0, 700.0)]) {
    testWidgets('resolve compare $w', (t) async {
      await shoot(
        t,
        'resolve.light.en.${w.toInt()}x${h.toInt()}',
        width: w,
        height: h,
      );
    }, skip: !Platform.isLinux);
  }

  testWidgets('resolve compare android', (t) async {
    await shoot(
      t,
      'resolve.android.light.en.390x844',
      width: 390,
      height: 844,
      android: true,
    );
  }, skip: !Platform.isLinux);
}
