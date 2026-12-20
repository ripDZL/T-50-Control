// Decompile functions that touch HID APIs, plus callers up to depth N.
// Usage: -postScript DumpHid.java <outfile> <depth>
import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.*;
import ghidra.program.model.listing.*;
import ghidra.program.model.symbol.*;
import ghidra.program.model.address.*;
import java.io.*;
import java.util.*;

public class DumpHid extends GhidraScript {
    @Override
    public void run() throws Exception {
        String[] args = getScriptArgs();
        String out = args.length > 0 ? args[0] : "/tmp/hid.c";
        int depth = args.length > 1 ? Integer.parseInt(args[1]) : 2;
        String[] apis = {"HidD_SetFeature", "HidD_GetFeature", "HidD_GetAttributes", "HidP_GetCaps",
            "HidD_GetProductString", "SetupDiGetClassDevsW", "WriteFile", "ReadFile", "CreateFileW"};
        Set<String> want = new HashSet<>(Arrays.asList(apis));
        FunctionManager fm = currentProgram.getFunctionManager();
        ReferenceManager rm = currentProgram.getReferenceManager();
        Map<Function, String> seeds = new LinkedHashMap<>();
        SymbolTable st = currentProgram.getSymbolTable();
        for (Symbol s : st.getExternalSymbols()) {
            if (!want.contains(s.getName())) continue;
            List<Address> targets = new ArrayList<>();
            targets.add(s.getAddress());
            for (Reference r : rm.getReferencesTo(s.getAddress())) targets.add(r.getFromAddress());
            // thunks
            for (Function f : fm.getFunctions(true)) {
                if (f.isThunk() && f.getThunkedFunction(true) != null
                        && f.getThunkedFunction(true).getName().equals(s.getName())) targets.add(f.getEntryPoint());
            }
            for (Address t : targets) {
                for (Reference r : rm.getReferencesTo(t)) {
                    Function f = fm.getFunctionContaining(r.getFromAddress());
                    if (f != null && !f.isThunk()) {
                        String prev = seeds.getOrDefault(f, "");
                        if (!prev.contains(s.getName())) seeds.put(f, prev + s.getName() + " ");
                    }
                }
            }
        }
        // only keep WriteFile/ReadFile/CreateFileW seeds if they also use HID stuff (MFC uses them a lot)
        Map<Function, String> hidSeeds = new LinkedHashMap<>();
        for (Map.Entry<Function, String> e : seeds.entrySet()) {
            String v = e.getValue();
            if (v.contains("Hid") || v.contains("SetupDi")) hidSeeds.put(e.getKey(), v);
        }
        Map<Function, Integer> all = new LinkedHashMap<>();
        Deque<Function> q = new ArrayDeque<>();
        for (Function f : hidSeeds.keySet()) { all.put(f, 0); q.add(f); }
        while (!q.isEmpty()) {
            Function f = q.poll();
            int d = all.get(f);
            if (d >= depth) continue;
            for (Function c : f.getCallingFunctions(monitor)) {
                if (!all.containsKey(c)) { all.put(c, d + 1); q.add(c); }
            }
        }
        DecompInterface di = new DecompInterface();
        di.openProgram(currentProgram);
        try (PrintWriter pw = new PrintWriter(new FileWriter(out))) {
            pw.println("// seeds:");
            for (Map.Entry<Function, String> e : hidSeeds.entrySet())
                pw.println("//  " + e.getKey().getName() + " @" + e.getKey().getEntryPoint() + " : " + e.getValue());
            for (Map.Entry<Function, Integer> e : all.entrySet()) {
                Function f = e.getKey();
                DecompileResults r = di.decompileFunction(f, 120, monitor);
                pw.println("\n// ===== " + f.getName() + " @" + f.getEntryPoint() + " depth=" + e.getValue()
                        + " size=" + f.getBody().getNumAddresses());
                StringBuilder callers = new StringBuilder();
                for (Function c : f.getCallingFunctions(monitor)) callers.append(c.getName()).append("@").append(c.getEntryPoint()).append(" ");
                pw.println("// callers: " + callers);
                if (r != null && r.decompileCompleted()) pw.println(r.getDecompiledFunction().getC());
                else pw.println("// decompile failed");
            }
        }
        println("wrote " + all.size() + " functions to " + out);
    }
}
