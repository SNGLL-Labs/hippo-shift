import { create } from "zustand";
import { persist } from "zustand/middleware";

type Theme = "dark" | "light";

type AppState = {
  selectedProjectId: string | null;
  setSelectedProjectId: (id: string | null) => void;
  theme: Theme;
  toggleTheme: () => void;
};

export const useAppStore = create<AppState>()(
  persist(
    (set, get) => ({
      selectedProjectId: null,
      setSelectedProjectId: (id) => set({ selectedProjectId: id }),
      theme: "light",
      toggleTheme: () => {
        const next = get().theme === "dark" ? "light" : "dark";
        document.documentElement.dataset.theme = next;
        set({ theme: next });
      },
    }),
    { name: "hippo-shift-preferences" },
  ),
);
