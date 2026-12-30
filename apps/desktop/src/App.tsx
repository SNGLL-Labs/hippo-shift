import { useEffect } from "react";
import { HashRouter, Navigate, Route, Routes } from "react-router-dom";
import { Toaster } from "sonner";

import { Shell } from "./components/layout";
import Agents from "./pages/Agents";
import Analysis from "./pages/Analysis";
import BranchesPage from "./pages/Branches";
import Compatibility from "./pages/Compatibility";
import Dashboard from "./pages/Dashboard";
import Endpoints from "./pages/Endpoints";
import DatabasePort from "./pages/DatabasePort";
import GithubPage from "./pages/Github";
import HistoryPage from "./pages/History";
import McpPage from "./pages/Mcp";
import Planner from "./pages/Planner";
import PullRequestsPage from "./pages/PullRequests";
import SourceControlPage from "./pages/SourceControl";
import StudioLocalServices from "./pages/StudioLocal";
import UpdatesPage from "./pages/Updates";
import Projects from "./pages/Projects";
import Providers from "./pages/Providers";
import Reports from "./pages/Reports";
import Requirements from "./pages/Requirements";
import Roadmap from "./pages/Roadmap";
import SettingsPage from "./pages/Settings";
import Skills from "./pages/Skills";
import Validation from "./pages/Validation";
import Workspace from "./pages/Workspace";
import { useAppStore } from "./stores/app";

export default function App() {
  const theme = useAppStore((state) => state.theme);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  return (
    <HashRouter>
      <Shell>
        <Routes>
          <Route path="/" element={<Dashboard />} />
          <Route path="/projects" element={<Projects />} />
          <Route path="/local" element={<StudioLocalServices />} />
          <Route path="/updates" element={<UpdatesPage />} />
          <Route path="/github" element={<GithubPage />} />
          <Route path="/source-control" element={<SourceControlPage />} />
          <Route path="/branches" element={<BranchesPage />} />
          <Route path="/pulls" element={<PullRequestsPage />} />
          <Route path="/requirements" element={<Requirements />} />
          <Route path="/providers" element={<Providers />} />
          <Route path="/agents" element={<Agents />} />
          <Route path="/skills" element={<Skills />} />
          <Route path="/mcp" element={<McpPage />} />
          <Route path="/analysis" element={<Analysis />} />
          <Route path="/endpoints" element={<Endpoints />} />
          <Route path="/planner" element={<Planner />} />
          <Route path="/workspace" element={<Workspace />} />
          <Route path="/database" element={<DatabasePort />} />
          <Route path="/validation" element={<Validation />} />
          <Route path="/compatibility" element={<Compatibility />} />
          <Route path="/history" element={<HistoryPage />} />
          <Route path="/reports" element={<Reports />} />
          <Route path="/settings" element={<SettingsPage />} />
          <Route path="/roadmap" element={<Roadmap />} />
          <Route path="*" element={<Navigate to="/" replace />} />
        </Routes>
      </Shell>
      <Toaster theme={theme} position="bottom-right" />
    </HashRouter>
  );
}
