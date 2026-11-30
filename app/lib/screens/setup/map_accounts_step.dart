import 'package:flutter/material.dart';

import '../../bridge/link/setup_model.dart';
import '../../design/components/wizard_step.dart';
import '../../design/tokens/space.g.dart';
import '../../l10n/generated/app_localizations.dart';
import 'setup_controller.dart';
import 'setup_widgets.dart';

class MapAccountsStep extends StatefulWidget {
  const MapAccountsStep({super.key, required this.setup});

  final SetupController setup;

  @override
  State<MapAccountsStep> createState() => _MapAccountsStepState();
}

class _MapAccountsStepState extends State<MapAccountsStep> {
  @override
  void initState() {
    super.initState();
    if (widget.setup.players == null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) widget.setup.loadPlayers();
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final s = widget.setup;
    final accounts = <(String, String), AccountDto>{
      for (final install in s.installs)
        if (install.granted)
          for (final account in install.accounts)
            (install.emulator, account.id): account,
    };
    final anyMapped = accounts.entries.any(
      (entry) => s.mappedPlayer(entry.key.$1, entry.value) != null,
    );
    return WizardStep(
      step: s.stepNumber,
      of: s.stepCount,
      title: l.setupMapTitle,
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: LsSpace.md,
        children: [
          StepText(l.setupMapBody),
          if (s.busy) StepText(l.setupChecking),
          if (accounts.isEmpty) StepText(l.setupMapEmpty),
          if (s.players != null)
            for (final entry in accounts.entries)
              _AccountMapping(
                key: ValueKey(entry.key),
                setup: s,
                emulator: entry.key.$1,
                account: entry.value,
              ),
          if (s.error case final error?)
            SetupError(
              state: error,
              cli: s.needsApply ? null : 'lemusync accounts map',
            ),
          if (s.players == null && s.error != null)
            OutlinedButton(
              onPressed: s.busy ? null : s.loadPlayers,
              child: Text(l.setupMapRetry),
            ),
        ],
      ),
      secondary: s.canGoBack
          ? WizardAction(label: l.setupBack, onPressed: s.goBack)
          : null,
      primary: WizardAction(
        label: anyMapped ? l.setupNext : l.setupMapSkip,
        onPressed: s.busy || s.players == null ? null : s.next,
      ),
    );
  }
}

class _AccountMapping extends StatefulWidget {
  const _AccountMapping({
    super.key,
    required this.setup,
    required this.emulator,
    required this.account,
  });

  final SetupController setup;
  final String emulator;
  final AccountDto account;

  @override
  State<_AccountMapping> createState() => _AccountMappingState();
}

class _AccountMappingState extends State<_AccountMapping> {
  String? _selected;

  Future<void> _map(String player) async {
    final s = widget.setup;
    final l = AppLocalizations.of(context);
    final outcome = await s.mapAccount(
      widget.emulator,
      widget.account,
      player,
      MapChoiceDto.ask,
    );
    if (!mounted || outcome is! MapOutcomeDto_NeedsChoice) return;

    final choice = await showDialog<MapChoiceDto>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(l.setupMapConflict),
        content: SingleChildScrollView(
          child: Text([l.setupMapConflictBody, ...outcome.games].join('\n')),
        ),
        actions: [
          TextButton(
            autofocus: true,
            onPressed: () => Navigator.pop(context),
            child: Text(MaterialLocalizations.of(context).cancelButtonLabel),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, MapChoiceDto.keep),
            child: Text(l.setupMapKeep),
          ),
          OutlinedButton(
            onPressed: () => Navigator.pop(context, MapChoiceDto.replace),
            child: Text(l.setupMapReplace),
          ),
        ],
      ),
    );
    if (!mounted || choice == null) return;
    if (choice == MapChoiceDto.replace) {
      final confirmed = await showDialog<bool>(
        context: context,
        builder: (context) => AlertDialog(
          title: Text(l.setupMapReplace),
          content: Text(l.setupMapReplaceBody),
          actions: [
            TextButton(
              autofocus: true,
              onPressed: () => Navigator.pop(context, false),
              child: Text(MaterialLocalizations.of(context).cancelButtonLabel),
            ),
            FilledButton(
              onPressed: () => Navigator.pop(context, true),
              child: Text(l.setupMapReplace),
            ),
          ],
        ),
      );
      if (!mounted || confirmed != true) return;
    }
    await s.mapAccount(widget.emulator, widget.account, player, choice);
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final s = widget.setup;
    final emulator = widget.emulator;
    final account = widget.account;
    final title = '$emulator · ${account.name ?? account.id}';
    final mapped = s.mappedPlayer(emulator, account);
    if (mapped != null) return Text(l.setupMapMapped(title, mapped));

    final available = s.availablePlayers(emulator);
    final selected = available.contains(_selected)
        ? _selected
        : s.proposedPlayer(emulator, account, available);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      spacing: LsSpace.sm,
      children: [
        Text(title),
        InputDecorator(
          decoration: InputDecoration(labelText: l.setupPlayerName),
          isEmpty: selected == null,
          child: DropdownButtonHideUnderline(
            child: DropdownButton<String>(
              value: selected,
              isExpanded: true,
              items: [
                for (final player in available)
                  DropdownMenuItem(value: player, child: Text(player)),
              ],
              onChanged: s.busy
                  ? null
                  : (player) => setState(() => _selected = player),
            ),
          ),
        ),
        OutlinedButton(
          onPressed: s.busy || selected == null ? null : () => _map(selected),
          child: Text(l.setupMapConfirm),
        ),
      ],
    );
  }
}
