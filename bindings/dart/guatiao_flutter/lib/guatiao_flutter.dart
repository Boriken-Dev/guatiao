// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Flutter widgets for guatiao values.
///
/// **Forms**: [IntakeFormView] draws a [FormModel], a schema and the form
/// it is shown with (guatiao_intake's sections, widget hints and
/// visibility), holding the value being filled in as a `guatiao.Value`.
library;

export 'src/form/field_schema.dart' show FieldSchema, VariantArm;
export 'src/form/form_model.dart'
    show
        FieldHints,
        FormFieldSlot,
        FormGroup,
        FormModel,
        FormPart,
        FormPartPending,
        FormPartReady,
        FormPartUnknown,
        PartFor,
        PathKind;
export 'src/form/form_view.dart'
    show
        ChoicesFor,
        EntryAdded,
        EntryBuilder,
        FieldBuilder,
        FieldChoices,
        FieldFrame,
        FieldFramed,
        FieldSubmitted,
        FormEntrySlot,
        FormFocusController,
        IntakeFormView,
        NewEntry,
        PickBytes,
        PickPath,
        SaveBytes,
        UnsetChoice;
export 'src/form/paths.dart'
    show entryPath, isBareName, keyedPath, memberPath, needsQuoting, ownerPath;
export 'src/form/prose.dart' show FormProse, FormProseBuilder;
export 'src/form/secret_copy.dart' show CopySecret;
export 'src/form/words.dart'
    show ChoiceText, FieldText, FormRefusal, FormWords, SectionText;
