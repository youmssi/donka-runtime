import { spawnSync } from 'node:child_process';
import process from 'node:process';
import { pathToFileURL } from 'node:url';

const scriptUrl = process.argv[1] ? pathToFileURL(process.argv[1]).href : '';

/** `git ls-remote --exit-code` answers 2 for a reference that is not there. */
const TAG_ABSENT = 2;

/**
 * Decides whether a candidate's Git tag and image tag are both free, from the two probes'
 * results. Anything it cannot read as "absent" refuses the candidate: a published candidate
 * must never be overwritten, so an unreadable answer fails closed rather than proceeding.
 *
 * `tag` is the result of `git ls-remote --exit-code --tags origin refs/tags/<tag>`;
 * `manifest` the result of `docker manifest inspect <image>:<tag>`.
 */
export function assertCandidateReferencesFree({ tag, manifest }) {
  if (tag.status === 0) {
    throw new Error('Candidate release tag already exists; choose a new -rc.N version.');
  }
  if (tag.status !== TAG_ABSENT) {
    throw new Error(`Could not confirm that the candidate release tag is unused (git exited ${tag.status}).`);
  }
  if (manifest.status === 0) {
    throw new Error('Candidate image tag already exists; choose a new -rc.N version.');
  }
  if (!/manifest unknown|no such manifest/i.test(manifest.stderr ?? '')) {
    // What the registry actually said: an operator needs it to tell a denial from an outage.
    const said = (manifest.stderr ?? '').trim();
    throw new Error(
      `Could not confirm that the candidate image tag is unused.${said ? ` The registry said: ${said}` : ''}`,
    );
  }
}

function probe(command, args) {
  const { status, stderr, error } = spawnSync(command, args, { encoding: 'utf8' });
  if (error) throw error;
  return { status, stderr };
}

if (import.meta.url === scriptUrl) {
  const { RELEASE_TAG, IMAGE, IMAGE_TAG } = process.env;
  try {
    for (const [name, value] of Object.entries({ RELEASE_TAG, IMAGE, IMAGE_TAG })) {
      if (!value) throw new Error(`${name} is required.`);
    }
    assertCandidateReferencesFree({
      tag: probe('git', ['ls-remote', '--exit-code', '--tags', 'origin', `refs/tags/${RELEASE_TAG}`]),
      manifest: probe('docker', ['manifest', 'inspect', `${IMAGE}:${IMAGE_TAG}`]),
    });
    process.stdout.write('Candidate release tag and image tag are both unused.\n');
  } catch (error) {
    process.stderr.write(`::error::${error.message}\n`);
    process.exitCode = 1;
  }
}
