@Tags(['golden'])
library;

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/design/components/confirm_dialog.dart';
import 'package:lemusync/design/components/conflict_compare.dart';
import 'package:lemusync/design/components/lease_badge.dart';
import 'package:lemusync/design/components/version_timeline.dart';
import 'package:lemusync/design/tokens/space.g.dart';

import '../../support/fonts.dart';
import '../../support/golden.dart';

const _sizes = [Size(390, 600), Size(900, 600)];
const _en = [Locale('en')];

void main() {
  setUpAll(loadBrandFonts);

  testWidgets('version_timeline', (t) async {
    await goldenMatrix(
      t,
      'version_timeline',
      () => Padding(
        padding: const EdgeInsets.all(LsSpace.lg),
        child: VersionTimeline(
          versions: const [
            TimelineVersion(
              id: 'a',
              device: 'Desktop',
              when: '2 min ago',
              size: '1.2 MB',
              current: true,
            ),
            TimelineVersion(
              id: 'b',
              device: 'Steam Deck',
              when: 'Yesterday',
              size: '1.1 MB',
            ),
            TimelineVersion(
              id: 'c',
              device: 'A phone with a rather long name',
              when: '3 days ago',
              size: '980 KB',
            ),
          ],
          onRestore: (_) {},
        ),
      ),
      sizes: _sizes,
      locales: _en,
    );
  }, skip: !Platform.isLinux);

  testWidgets('lease_badge', (t) async {
    await goldenMatrix(
      t,
      'lease_badge',
      () => const Padding(
        padding: EdgeInsets.all(LsSpace.lg),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: LsSpace.md,
          children: [
            LeaseBadge(device: 'Desktop', age: '2 min', stale: false),
            LeaseBadge(device: 'Steam Deck', age: '3 h', stale: true),
          ],
        ),
      ),
      sizes: _sizes,
      locales: _en,
    );
  }, skip: !Platform.isLinux);

  testWidgets('conflict_compare', (t) async {
    await goldenMatrix(
      t,
      'conflict_compare',
      () => Padding(
        padding: const EdgeInsets.all(LsSpace.lg),
        child: SingleChildScrollView(
          child: ConflictCompare(
            heads: const [
              CompareHead(
                id: 'a',
                device: 'Desktop',
                when: '2 min ago',
                size: '1.2 MB',
                files: 3,
              ),
              CompareHead(
                id: 'b',
                device: 'Steam Deck',
                when: '5 min ago',
                size: '1.1 MB',
                files: 1,
              ),
            ],
            onChoose: (_) {},
          ),
        ),
      ),
      sizes: _sizes,
      locales: _en,
    );
  }, skip: !Platform.isLinux);

  testWidgets('confirm_dialog', (t) async {
    await goldenMatrix(
      t,
      'confirm_dialog',
      () => const ConfirmDialog(
        title: 'Restore this version?',
        body: 'Your current save will be backed up first.',
        confirmLabel: 'Restore',
        destructive: true,
      ),
      sizes: _sizes,
      locales: _en,
    );
  }, skip: !Platform.isLinux);
}
