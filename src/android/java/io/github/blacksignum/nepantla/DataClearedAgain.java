// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;
import android.os.PersistableBundle;
import android.util.Log;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

public final class DataClearedAgain extends JobService {
    private static final String UID = "uid", NAME = "name", WHEN = "when";
    private static final long FIRST_MS = 30_000, LONGEST_MS = 30L * 24 * 3600 * 1000;

    static synchronized void plan(Context context, int uid, String name, long when) {
        PersistableBundle b = new PersistableBundle();
        b.putInt(UID, uid);
        b.putString(NAME, name);
        b.putLong(WHEN, when);
        try {
            JobScheduler jobs = context.getSystemService(JobScheduler.class);
            JobInfo job = new JobInfo.Builder(id(jobs.getAllPendingJobs(), uid, name), new ComponentName(context, DataClearedAgain.class))
                    .setMinimumLatency(FIRST_MS).setBackoffCriteria(FIRST_MS, JobInfo.BACKOFF_POLICY_EXPONENTIAL)
                    .setPersisted(true).setExtras(b).build();
            if (jobs.schedule(job) == JobScheduler.RESULT_SUCCESS) return;
            Log.w(Factory.TAG, "cleared data: no later report");
        } catch (RuntimeException e) {
            Log.w(Factory.TAG, "cleared data: no later report", e);
        }
    }

    static synchronized void cancel(Context context, int uid, String name, long when) {
        try {
            JobScheduler jobs = context.getSystemService(JobScheduler.class);
            for (JobInfo job : jobs.getAllPendingJobs()) {
                // The app may have been cleared again meanwhile.
                if (same(job, uid, name) && job.getExtras().getLong(WHEN) == when) jobs.cancel(job.getId());
            }
        } catch (RuntimeException e) {
            Log.w(Factory.TAG, "cleared data: later report not cancelled", e);
        }
    }

    // Two apps can have the same sum, and the job of one would replace the other's.
    private static int id(List<JobInfo> pending, int uid, String name) {
        Set<Integer> taken = new HashSet<>();
        for (JobInfo job : pending) {
            if (same(job, uid, name)) return job.getId();
            taken.add(job.getId());
        }
        int id = 31 * uid + name.hashCode();
        while (taken.contains(id)) id++;
        return id;
    }

    private static boolean same(JobInfo job, int uid, String name) {
        PersistableBundle b = job.getExtras();
        return b.getInt(UID, -1) == uid && name.equals(b.getString(NAME));
    }

    @Override
    public boolean onStartJob(final JobParameters job) {
        final PersistableBundle b = job.getExtras();
        final long when = b.getLong(WHEN);
        new Thread("NepantlaCleared") {
            @Override
            public void run() {
                boolean over = DataCleared.reported(b.getInt(UID), b.getString(NAME, ""), when)
                        || System.currentTimeMillis() - when > LONGEST_MS;
                jobFinished(job, !over);
            }
        }.start();
        return true;
    }

    @Override
    public boolean onStopJob(JobParameters job) {
        return true;
    }
}
