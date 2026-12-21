import 'package:flutter/material.dart';

import '../design/design.dart';
import '../design/tokens/colors.g.dart';
import '../design/tokens/size.g.dart';
import '../design/tokens/space.g.dart';
import '../design/tokens/type.g.dart';
import '../l10n/generated/app_localizations.dart';

// Layout-only width of a gallery tile; not a design value.
const double _card = 300;

// Layout-only height of the gallery's timeline sample.
const double _timeline = 260;

class SurfacesSection extends StatelessWidget {
  const SurfacesSection({super.key});

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    return Wrap(
      spacing: LsSpace.md,
      runSpacing: LsSpace.md,
      children: [
        for (final level in LsSurfaceLevel.values)
          SizedBox(
            width: _card,
            child: LsSurface(
              level: level,
              child: Text(
                level.name,
                style: LsType.title.copyWith(color: c.onSurface),
              ),
            ),
          ),
      ],
    );
  }
}

class BadgesSection extends StatelessWidget {
  const BadgesSection({super.key});

  @override
  Widget build(BuildContext context) => Wrap(
    spacing: LsSpace.lg,
    runSpacing: LsSpace.md,
    children: [
      for (final s in LsStatus.values) ...[
        StatusBadge(status: s),
        StatusBadge(status: s, compact: true),
      ],
    ],
  );
}

class RingsSection extends StatelessWidget {
  const RingsSection({super.key});

  @override
  Widget build(BuildContext context) => Wrap(
    spacing: LsSpace.lg,
    runSpacing: LsSpace.md,
    children: [
      const ProgressRing(value: 0.5, semanticsLabel: 'Half done'),
      const ProgressRing(),
      for (final s in LsStatus.values)
        ProgressRing(value: 0.75, status: s, semanticsLabel: s.name),
    ],
  );
}

class HeroesSection extends StatelessWidget {
  const HeroesSection({super.key});

  @override
  Widget build(BuildContext context) => Column(
    spacing: LsSpace.md,
    children: [
      for (final s in LsStatus.values)
        StatusHero(
          status: s,
          uploads: s == LsStatus.syncing ? 3 : 0,
          downloads: s == LsStatus.syncing ? 2 : 0,
          detail: s.name,
          onSync: () {},
        ),
    ],
  );
}

class BannersSection extends StatelessWidget {
  const BannersSection({super.key});

  @override
  Widget build(BuildContext context) => Column(
    spacing: LsSpace.md,
    children: [
      for (final s in LsStatus.values)
        LsBanner(
          tone: s,
          message: s.label(AppLocalizations.of(context)),
          actionLabel: AppLocalizations.of(context).actionRetry,
          onAction: () {},
        ),
    ],
  );
}

class CardsSection extends StatelessWidget {
  const CardsSection({super.key, this.horizontalArt, this.verticalArt});

  final String? horizontalArt;
  final String? verticalArt;

  GameCard _game(
    LsStatus s, {
    bool selected = false,
    String emulator = 'Ryujinx',
    String? id,
    String? art,
  }) => GameCard(
    title: 'Mario Kart 8 Deluxe',
    emulator: emulator,
    emulatorId: id,
    gameKey: 'mario-kart-8-deluxe',
    art: art,
    status: s,
    selected: selected,
    lastSynced: '2 min ago',
    lease: s == LsStatus.attention ? 'In use on Desktop' : null,
    onPlay: () {},
    onTap: () {},
  );

  @override
  Widget build(BuildContext context) => Wrap(
    spacing: LsSpace.md,
    runSpacing: LsSpace.md,
    children: [
      SizedBox(
        width: _card,
        child: _game(
          LsStatus.synced,
          emulator: 'Dolphin',
          id: 'dolphin',
          art: horizontalArt,
        ),
      ),
      SizedBox(
        width: _card,
        child: _game(
          LsStatus.synced,
          emulator: 'Cemu',
          id: 'cemu',
          art: verticalArt,
        ),
      ),
      for (final s in LsStatus.values) SizedBox(width: _card, child: _game(s)),
      SizedBox(width: _card, child: _game(LsStatus.synced, selected: true)),
      SizedBox(
        width: _card,
        child: _game(LsStatus.synced, emulator: 'Dolphin', id: 'dolphin'),
      ),
      SizedBox(
        width: _card,
        child: _game(LsStatus.synced, emulator: 'Cemu', id: 'cemu'),
      ),
      const Row(
        mainAxisSize: MainAxisSize.min,
        spacing: LsSpace.md,
        children: [
          EmulatorMark(emulator: 'dolphin', size: LsSize.iconMd),
          EmulatorMark(emulator: 'cemu', size: LsSize.iconMd),
          EmulatorMark(emulator: 'other', size: LsSize.iconMd),
        ],
      ),
    ],
  );
}

class SetupSection extends StatelessWidget {
  const SetupSection({super.key});

  @override
  Widget build(BuildContext context) => Wrap(
    spacing: LsSpace.lg,
    runSpacing: LsSpace.lg,
    children: [
      _card1(
        WizardStep(
          title: 'Choose a passphrase',
          body: const SecretField(label: 'Passphrase', newSecret: true),
          step: 3, // brand-literal-ok: sample step numbers, not a design value
          of: 5, // brand-literal-ok: sample step numbers, not a design value
          primary: WizardAction(label: 'Next', onPressed: () {}),
          secondary: WizardAction(label: 'Back', onPressed: () {}),
        ),
      ),
      const SizedBox(
        width: _card,
        child: SecretField(label: 'Passphrase'),
      ),
    ],
  );

  static Widget _card1(Widget child) => SizedBox(width: _card, child: child);
}

class StatesSection extends StatelessWidget {
  const StatesSection({super.key});

  @override
  Widget build(BuildContext context) => Column(
    spacing: LsSpace.lg,
    children: [
      const EmptyState(title: 'No games yet', body: 'Add an emulator folder'),
      ErrorState(
        title: 'Could not reach your storage',
        body: 'Check your connection',
        onRetry: () {},
      ),
    ],
  );
}

Widget _sampleTimeline() => VersionTimeline(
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
  ],
  onRestore: (_) {},
);

class FlowSection extends StatelessWidget {
  const FlowSection({super.key});

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    spacing: LsSpace.lg,
    children: [
      const LeaseBadge(device: 'Desktop', age: '2 min', stale: false),
      const LeaseBadge(device: 'Steam Deck', age: '3 h', stale: true),
      SizedBox(height: _timeline, child: _sampleTimeline()),
      ConflictCompare(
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
      Wrap(
        spacing: LsSpace.md,
        children: [
          OutlinedButton(
            onPressed: () => ConfirmDialog.show(
              context,
              title: 'Restore this version?',
              body: 'Your current save will be backed up first.',
              confirmLabel: 'Restore',
            ),
            child: const Text('Confirm dialog'),
          ),
          OutlinedButton(
            onPressed: () => ConfirmDialog.show(
              context,
              title: 'Replace saves?',
              body: 'Your current save will be backed up first.',
              confirmLabel: 'Replace',
              destructive: true,
            ),
            child: const Text('Destructive confirm dialog'),
          ),
        ],
      ),
    ],
  );
}

class DeviceChipSection extends StatelessWidget {
  const DeviceChipSection({super.key});

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    spacing: LsSpace.md,
    children: [
      const DeviceChip(name: 'Steam Deck'),
      DeviceChip(
        name: 'Desktop',
        mark: AppLocalizations.of(context).devicesThisDevice,
      ),
      const DeviceChip(
        name: 'Living room mini PC with a rather long device name',
      ),
    ],
  );
}

class ActivitySection extends StatelessWidget {
  const ActivitySection({super.key});

  static const _list = ActivityList(
    rows: [
      ActivityRow(
        status: LsStatus.synced,
        icon: LsIcons.synced,
        title: 'Synced',
        subtitle: 'Zelda · Daniel',
        when: '2 min ago',
      ),
      ActivityRow(
        status: LsStatus.attention,
        icon: LsIcons.attention,
        title: 'Conflict',
        subtitle: 'Mario Kart',
        when: '1 hour ago',
      ),
      ActivityRow(
        status: LsStatus.error,
        icon: LsIcons.error,
        title: 'Storage unreachable',
        when: '3 hours ago',
      ),
    ],
  );

  @override
  Widget build(BuildContext context) =>
      const SizedBox(height: _timeline, child: _list);
}
