export interface NavItem {
  id: string;
  label: string;
  phase: number;
}

export const NAV_ITEMS: NavItem[] = [
  { id: "dashboard", label: "Dashboard", phase: 2 },
  { id: "new_inspection", label: "New Inspection", phase: 2 },
  { id: "hardware_overview", label: "Hardware Overview", phase: 2 },
  { id: "diagnostics", label: "Diagnostics", phase: 3 },
  { id: "stress_testing", label: "Stress Testing", phase: 5 },
  { id: "benchmarking", label: "Benchmarking", phase: 5 },
  { id: "physical_inspection", label: "Physical Inspection", phase: 5 },
  { id: "hardware_history", label: "Hardware History", phase: 5 },
  { id: "reports", label: "Reports", phase: 6 },
  { id: "history", label: "Inspection History", phase: 2 },
  { id: "settings", label: "Settings", phase: 2 },
  { id: "about", label: "About", phase: 2 },
];
