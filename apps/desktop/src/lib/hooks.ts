import { useQuery } from "@tanstack/react-query";

import { api } from "./ipc";
import { useAppStore } from "../stores/app";

export function useSelectedProject() {
  const projectId = useAppStore((state) => state.selectedProjectId);
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const project = projects.data?.find((candidate) => candidate.id === projectId) ?? null;

  return {
    projectId,
    project,
    projects: projects.data ?? [],
    isLoading: projects.isLoading,
  };
}
