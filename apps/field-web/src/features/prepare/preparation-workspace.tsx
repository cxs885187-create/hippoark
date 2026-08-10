"use client";

import { useState } from "react";

import { ConsentWizard } from "../consent/consent-wizard";
import { SubjectSelector, demoSubjects } from "../subjects/subject-selector";
import { DevicePreflight } from "./device-preflight";
import { createPreparationWorkspaceState, resetPreparationWorkspaceForSubject } from "./preparation-workspace-model.ts";
import { ResearchCondition } from "./research-condition";
import { SessionLauncher } from "./session-launcher";
import { PreflightCheckId, PreflightStatus } from "./session-launcher-model.ts";

export function PreparationWorkspace() {
  const [workspace, setWorkspace] = useState(() => createPreparationWorkspaceState(demoSubjects[0]?.id ?? "subject-a"));

  function updateCheck(id: PreflightCheckId, status: PreflightStatus) {
    setWorkspace((current) => ({
      ...current,
      checks: { ...current.checks, [id]: status },
    }));
  }

  const { checks, condition, consentConfirmation, selectedSubjectId } = workspace;

  return (
    <div className="mx-auto grid max-w-7xl gap-6 px-5 py-10 md:grid-cols-[0.9fr_1.1fr] md:px-8 md:py-14">
      <div className="grid content-start gap-6">
        <SubjectSelector
          onSelect={(subject) => setWorkspace((current) => resetPreparationWorkspaceForSubject(current, subject.id))}
          selectedSubjectId={selectedSubjectId}
          subjects={demoSubjects}
        />
        <ResearchCondition
          key={`condition-${selectedSubjectId}`}
          onConditionChange={(savedCondition) =>
            setWorkspace((current) =>
              current.selectedSubjectId === savedCondition.subjectId ? { ...current, condition: savedCondition } : current,
            )
          }
          subjectId={selectedSubjectId}
        />
        <SessionLauncher
          checks={checks}
          condition={condition}
          consentConfirmation={consentConfirmation}
          subjectId={selectedSubjectId}
        />
      </div>
      <div className="grid gap-6">
        <ConsentWizard
          key={`consent-${selectedSubjectId}`}
          onConfirmed={(confirmation) =>
            setWorkspace((current) =>
              current.selectedSubjectId === confirmation.subjectId ? { ...current, consentConfirmation: confirmation } : current,
            )
          }
          subjectId={selectedSubjectId}
        />
        <DevicePreflight key={`preflight-${selectedSubjectId}`} checks={checks} onChange={updateCheck} />
      </div>
    </div>
  );
}
